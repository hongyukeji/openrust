use super::{PendingHint, WebhookHint};
use crate::{
    Error, Result,
    storage::{database_clock, scope_key},
};
use openrust::{
    database::{
        Connection, Value,
        query::{Builder, Record},
    },
    queue::{DispatchOptions, DispatchResult, Payload, QueueError, QueueManager},
    support::Str,
};
use std::sync::Arc;

const RUNNING_GRACE_SECONDS: i64 = 60;

pub(crate) fn expired_condition(clock: &str) -> String {
    format!(
        "expires_at <= {clock} and (status <> 'running' or expires_at <= {clock} - {RUNNING_GRACE_SECONDS})"
    )
}

/// 收尾失联任务时不重新执行未经验证的提示，也不覆盖 Worker 写入的终态。
pub(crate) async fn recover_expired_hints(
    connection: Connection,
    scope: &str,
    limit: u32,
    pretend: bool,
) -> Result<u64> {
    expired_hints(connection, scope, limit, pretend, true).await
}

/// 清理本范围已过期提示，给领到提示的 Worker 保留退出时间。
pub(crate) async fn prune_expired_hints(
    connection: Connection,
    scope: &str,
    limit: u32,
    pretend: bool,
) -> Result<u64> {
    expired_hints(connection, scope, limit, pretend, false).await
}

async fn expired_hints(
    connection: Connection,
    scope: &str,
    limit: u32,
    pretend: bool,
    recover: bool,
) -> Result<u64> {
    if !super::valid_identifier(scope) || !(1..=500).contains(&limit) {
        return Err(Error::InvalidConfig("unverified_hint_retention"));
    }
    let clock = database_clock(&connection);
    let key = scope_key(scope);
    let expired = || {
        let query = connection
            .table("webhook_hints")
            .r#where("scope_key", "=", key.as_str())
            .where_exact_text("scope", scope)
            .where_raw(&expired_condition(clock), Vec::new());
        if recover {
            query.where_in(
                "status",
                vec![Value::from("pending"), Value::from("running")],
            )
        } else {
            query
        }
    };
    let ids = expired()
        .use_write_pdo()
        .order_by_column("expires_at", "asc")
        .order_by_column("id", "asc")
        .limit(u64::from(limit))
        .pluck_values("id")
        .await?;
    if ids.is_empty() || pretend {
        return Ok(ids.len() as u64);
    }
    let candidates = expired().where_in("id", ids);
    if !recover {
        return Ok(candidates.delete().await?);
    }
    let status = openrust::database::query::Expression::new(
        "CASE WHEN status = 'pending' THEN 'expired' ELSE 'failed' END",
    );
    Ok(candidates
        .update_with([("status".into(), status.into())].into_iter().collect())
        .await?)
}

#[derive(Clone)]
pub(super) struct HintStore {
    database: Connection,
    scope: String,
    profile: String,
}

impl HintStore {
    pub(super) fn new(database: Connection, scope: &str, profile: &str) -> Self {
        Self {
            database,
            scope: scope.to_owned(),
            profile: profile.to_owned(),
        }
    }

    pub(super) fn scope(&self) -> &str {
        &self.scope
    }
    pub(super) fn profile(&self) -> &str {
        &self.profile
    }

    pub(super) fn limiter_key(&self) -> String {
        format!(
            "webhook-client:hint:{}:{}",
            scope_key(&self.scope),
            scope_key(&self.profile)
        )
    }

    pub(super) fn new_hint(&self, revision: String, task_id: String) -> Result<PendingHint> {
        Ok(PendingHint {
            id: Str::uuid().map_err(|_| Error::InvalidRecord)?.to_string(),
            revision,
            task_id,
        })
    }

    pub(super) async fn save_and_enqueue(
        &self,
        hint: PendingHint,
        queue: Arc<QueueManager>,
        task: Payload,
        destination: DispatchOptions,
    ) -> Result<()> {
        let mut transaction = self.database.begin_transaction().await?;
        let result = async {
            let clock = database_clock(&self.database);
            let expiry = transaction
                .select_one(&format!("select {clock} + 300 as expires_at"), &[])
                .await?
                .and_then(|row| row.get("expires_at").cloned())
                .ok_or(Error::InvalidRecord)?;
            let row: Record = [
                ("id".into(), hint.id.into()),
                ("scope_key".into(), scope_key(&self.scope).into()),
                ("scope".into(), self.scope.as_str().into()),
                ("profile".into(), self.profile.as_str().into()),
                ("revision".into(), hint.revision.into()),
                ("task_id".into(), hint.task_id.into()),
                ("status".into(), "pending".into()),
                ("expires_at".into(), expiry),
            ]
            .into_iter()
            .collect();
            transaction.table("webhook_hints").insert(&[row]).await?;
            match queue
                .dispatch_in_database_transaction(task, destination, &mut transaction)
                .await?
            {
                DispatchResult::Queued(_) => Ok(()),
                _ => Err(QueueError::InvalidConfiguration.into()),
            }
        }
        .await;
        match result {
            Ok(()) => Ok(transaction.commit().await?),
            Err(error) => {
                transaction.roll_back(None).await?;
                Err(error)
            }
        }
    }

    fn receipt(&self, id: &str, revision: &str) -> Builder<'static> {
        self.database
            .table("webhook_hints")
            .r#where("id", "=", id)
            .where_exact_text("id", id)
            .r#where("scope_key", "=", scope_key(&self.scope))
            .where_exact_text("scope", &self.scope)
            .where_exact_text("profile", &self.profile)
            .where_exact_text("revision", revision)
    }

    pub(super) async fn claim(
        &self,
        id: &str,
        revision: &str,
        claim: &str,
    ) -> Result<Option<WebhookHint>> {
        let clock = database_clock(&self.database);
        let changed = self
            .receipt(id, revision)
            .r#where("status", "=", "pending")
            .where_raw(&format!("expires_at > {clock}"), vec![])
            .update(
                [
                    ("status".to_owned(), Value::from("running")),
                    ("claim_key".to_owned(), Value::from(claim)),
                ]
                .into_iter()
                .collect::<Record>(),
            )
            .await?;
        if changed == 0 {
            self.receipt(id, revision)
                .r#where("status", "=", "pending")
                .where_raw(&format!("expires_at <= {clock}"), vec![])
                .update(openrust::database::query::Record::from([(
                    "status".to_owned(),
                    Value::from("expired"),
                )]))
                .await?;
            return Ok(None);
        }
        let row = self
            .receipt(id, revision)
            .r#where("claim_key", "=", claim)
            .r#where("status", "=", "running")
            .use_write_pdo()
            .select(["task_id", "expires_at"])
            .first_row()
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let Some(Value::Text(task_id)) = row.get("task_id") else {
            return Err(Error::InvalidRecord);
        };
        let Some(Value::Integer(expires_at)) = row.get("expires_at") else {
            return Err(Error::InvalidRecord);
        };
        Ok(Some(WebhookHint {
            id: id.to_owned(),
            scope: self.scope.clone(),
            profile: self.profile.clone(),
            revision: revision.to_owned(),
            task_id: task_id.clone(),
            expires_at: *expires_at,
        }))
    }

    fn running(&self, hint: &WebhookHint, claim: &str) -> Builder<'static> {
        self.receipt(hint.id(), hint.revision())
            .r#where("claim_key", "=", claim)
            .where_exact_text("task_id", hint.task_id())
            .r#where("status", "=", "running")
    }

    // 登记核对可能等待外部资源。无论返回何种结果，都按写库时间复核。
    pub(super) async fn can_process(&self, hint: &WebhookHint, claim: &str) -> Result<bool> {
        let clock = database_clock(&self.database);
        if self
            .running(hint, claim)
            .use_write_pdo()
            .where_raw(&format!("expires_at > {clock}"), vec![])
            .select(["id"])
            .first_row()
            .await?
            .is_some()
        {
            return Ok(true);
        }
        self.running(hint, claim)
            .where_raw(&format!("expires_at <= {clock}"), vec![])
            .update(
                [("status".to_owned(), Value::from("expired"))]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await?;
        Ok(false)
    }

    // 超时可能中断正常收尾。重复失败回调不得覆盖已落库的处理结果。
    pub(super) async fn fail_unfinished(
        &self,
        id: &str,
        revision: &str,
        claim: &str,
    ) -> Result<()> {
        self.receipt(id, revision)
            .where_raw(
                "(status = 'pending' OR (status = 'running' AND claim_key = ?))",
                vec![Value::from(claim)],
            )
            .update(
                [("status".to_owned(), Value::from("failed"))]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await?;
        Ok(())
    }

    pub(super) async fn finish(
        &self,
        hint: &WebhookHint,
        claim: &str,
        status: &str,
    ) -> Result<bool> {
        let changed = self
            .running(hint, claim)
            .update(
                [("status".to_owned(), Value::from(status))]
                    .into_iter()
                    .collect::<Record>(),
            )
            .await?;
        if changed > 1 {
            return Err(Error::InvalidRecord);
        }
        Ok(changed == 1)
    }
}
