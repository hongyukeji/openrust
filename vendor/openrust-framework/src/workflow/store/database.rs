use std::{collections::BTreeMap, time::Duration};

use jiff::{Timestamp, tz::TimeZone};

use super::{
    Claim, Created, Delivery, Entry, EntryStatus, Filter, Lease, NewRun, Outcome, RunRecord, Waited,
};
use crate::workflow::{RunId, RunInfo, Status, tables::ARCHIVE};
use crate::{
    Result,
    config::workflow::DatabaseStore as Settings,
    database::{
        Connection, Row, Transaction, Value,
        query::{Conditions, Record},
    },
    fail,
};

/// 工作流运行的数据库存储。
#[derive(Clone)]
pub struct DatabaseStore {
    connection: Connection,
    settings: Settings,
}

impl DatabaseStore {
    pub fn new(connection: Connection, settings: Settings) -> Result<Self> {
        for table in [
            &settings.runs_table,
            &settings.steps_table,
            &settings.waits_table,
            &settings.resumes_table,
            &settings.attributes_table,
        ] {
            connection.queue_table(table)?;
        }
        Ok(Self {
            connection,
            settings,
        })
    }

    /// 原子保存运行、唯一键、预先领取的 token 和属性。
    pub async fn create(&self, input: NewRun) -> Result<Created> {
        let id = input.id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        let row = Record::from([
            ("id".into(), id.as_str().into()),
            ("workflow".into(), input.workflow.into()),
            ("input".into(), input.input.into()),
            ("context".into(), input.context.into()),
            ("connection".into(), input.connection.into()),
            ("queue".into(), input.queue.into()),
            ("status".into(), Status::Pending.as_str().into()),
            ("wake_at".into(), date(input.wake_at)),
            ("wake_nanos".into(), subsecond(input.wake_at).into()),
            ("created_at".into(), date(input.created_at)),
            (
                "unique_key".into(),
                input.unique.as_deref().map_or(Value::Null, Value::from),
            ),
            ("purge_data".into(), input.purge.into()),
        ]);
        let inserted = tx
            .table(self.settings.runs_table.as_str())
            .insert_or_ignore(std::slice::from_ref(&row))
            .await?;
        if inserted == 0 {
            let owner = if let Some(key) = &input.unique {
                tx.table(self.settings.runs_table.as_str())
                    .r#where("unique_key", "=", key)
                    .lock_for_update()
                    .first_row()
                    .await?
            } else {
                None
            };
            tx.roll_back(None).await?;
            return match owner {
                Some(row) if Some(text(&row, "unique_key")?) == input.unique.as_deref() => {
                    Ok(Created::Existing(text(&row, "id")?.parse()?))
                }
                Some(_) => Err(fail("工作流唯一键在当前数据库排序规则下发生冲突")),
                None => Err(fail("无法保存工作流运行")),
            };
        }
        // MySQL 的 INSERT IGNORE 会把截断降级为警告，即使受影响行数为一。
        let verify = matches!(
            tx.driver(),
            crate::database::Driver::MySql | crate::database::Driver::MariaDb
        );
        if verify {
            let saved = tx
                .table(self.settings.runs_table.as_str())
                .r#where("id", "=", id.as_str())
                .first_row()
                .await?
                .ok_or_else(|| fail("工作流运行写入后缺失"))?;
            for column in [
                "workflow",
                "input",
                "context",
                "connection",
                "queue",
                "unique_key",
            ] {
                if saved.get(column) != row.get(column) {
                    return Err(fail("工作流运行写入不完整"));
                }
            }
        }
        for token in input.tokens {
            let added = tx
                .table(self.settings.waits_table.as_str())
                .insert_or_ignore(&[Record::from([
                    ("token".into(), token.as_str().into()),
                    ("run_id".into(), id.as_str().into()),
                ])])
                .await?;
            if added == 0 || verify {
                let owner = tx
                    .table(self.settings.waits_table.as_str())
                    .r#where("token", "=", &token)
                    .lock_for_update()
                    .first_row()
                    .await?
                    .ok_or_else(|| fail("无法读取工作流等待所有者"))?;
                require_token(&owner, &token)?;
                let owner: RunId = text(&owner, "run_id")?.parse()?;
                if owner.to_string() != id {
                    tx.roll_back(None).await?;
                    return Ok(Created::Taken { token, owner });
                }
            }
        }
        for (name, value) in input.attributes {
            tx.table(self.settings.attributes_table.as_str())
                .insert(&[Record::from([
                    ("run_id".into(), id.as_str().into()),
                    ("name".into(), name.into()),
                    ("value".into(), value.into()),
                ])])
                .await?;
        }
        tx.commit().await?;
        Ok(Created::Saved)
    }

    /// 通过条件更新发放独立的租约令牌。
    pub async fn claim(&self, id: RunId, duration: Duration) -> Result<Claim> {
        self.claim_matching(id, duration, None).await
    }

    async fn claim_matching(
        &self,
        id: RunId,
        duration: Duration,
        scheduled_for: Option<Timestamp>,
    ) -> Result<Claim> {
        let now = Timestamp::now();
        let until = now.checked_add(duration)?;
        let key = id.to_string();
        let lease = Lease::generate();
        let mut tx = self.connection.begin_transaction().await?;
        let mut candidate = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .where_in(
                "status",
                [Status::Pending, Status::Running, Status::Waiting]
                    .into_iter()
                    .map(|status| status.as_str().into())
                    .collect(),
            )
            .where_nested(|query| lease_available(query, now));
        if let Some(deadline) = scheduled_for {
            candidate = candidate.r#where("wake_at", "=", date(deadline)).r#where(
                "wake_nanos",
                "=",
                subsecond(deadline),
            );
        }
        let changed = candidate
            .update(Record::from([
                ("status".into(), Status::Running.as_str().into()),
                ("leased_until".into(), date(until)),
                ("lease_nanos".into(), subsecond(until).into()),
                ("lease_token".into(), lease.as_str().into()),
            ]))
            .await?;
        let row = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .first_row()
            .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(Claim::Ended);
        };
        let mut run = decode(row)?;
        if changed == 0 {
            tx.commit().await?;
            return Ok(if run.status.has_ended() {
                Claim::Ended
            } else if scheduled_for.is_some() && run.wake_at != scheduled_for {
                Claim::Superseded
            } else {
                Claim::Held
            });
        }
        run.attributes = read_attributes(
            tx.table(self.settings.attributes_table.as_str())
                .r#where("run_id", "=", key.as_str())
                .get_rows()
                .await?,
        )?;
        let entries = tx
            .table(self.settings.steps_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .order_by_column("id", "asc")
            .get_rows()
            .await?
            .into_iter()
            .map(decode_entry)
            .collect::<Result<Vec<_>>>()?;
        tx.commit().await?;
        Ok(Claim::Claimed {
            run: Box::new(run),
            entries,
            lease,
        })
    }

    pub async fn find(&self, id: RunId) -> Result<Option<RunRecord>> {
        let key = id.to_string();
        let row = self
            .connection
            .table(self.settings.runs_table.as_str())
            .use_write_connection()
            .r#where("id", "=", key.as_str())
            .first_row()
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut run = decode(row)?;
        run.attributes = read_attributes(
            self.connection
                .table(self.settings.attributes_table.as_str())
                .use_write_connection()
                .r#where("run_id", "=", key.as_str())
                .get_rows()
                .await?,
        )?;
        Ok(Some(run))
    }

    /// 取得运行的写锁并校验当前租约。先执行写入以避免 SQLite 的读事务升级竞争。
    async fn holding(&self, tx: &mut Transaction, key: &str, lease: &Lease) -> Result<Option<Row>> {
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key)
            .r#where("status", "=", Status::Running.as_str())
            .where_exact_text("lease_token", lease.as_str())
            // 取锁时不能用调用方提供的值覆盖原令牌。
            .update(Record::from([(
                "status".into(),
                Status::Running.as_str().into(),
            )]))
            .await?;
        Ok(tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key)
            .r#where("status", "=", Status::Running.as_str())
            .where_exact_text("lease_token", lease.as_str())
            .lock_for_update()
            .first_row()
            .await?)
    }

    pub async fn record(&self, id: RunId, lease: &Lease, entry: Entry) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        let existing = tx
            .table(self.settings.steps_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .r#where("kind", "=", entry.kind.as_str())
            .r#where("name", "=", &entry.name)
            .first_row()
            .await?;
        let mut row = Record::from([
            ("status".into(), entry.status.as_str().into()),
            ("tries".into(), i64::from(entry.tries).into()),
            (
                "output".into(),
                entry.output.map_or(Value::Null, Value::from),
            ),
            ("error".into(), entry.error.map_or(Value::Null, Value::from)),
            ("wake_at".into(), entry.wake_at.map_or(Value::Null, date)),
            (
                "wake_nanos".into(),
                entry.wake_at.map_or(0, subsecond).into(),
            ),
            (
                "finished_at".into(),
                entry.finished_at.map_or(Value::Null, date),
            ),
        ]);
        if let Some(existing) = existing {
            if text(&existing, "name")? != entry.name {
                tx.roll_back(None).await?;
                return Err(fail("工作流步骤名称在当前数据库排序规则下发生冲突"));
            }
            tx.table(self.settings.steps_table.as_str())
                .r#where("run_id", "=", key.as_str())
                .r#where("kind", "=", entry.kind.as_str())
                .r#where("name", "=", &entry.name)
                .update(row)
                .await?;
        } else {
            row.extend(Record::from([
                ("run_id".into(), key.into()),
                ("kind".into(), entry.kind.as_str().into()),
                ("name".into(), entry.name.into()),
                ("started_at".into(), date(entry.started_at)),
            ]));
            tx.table(self.settings.steps_table.as_str())
                .insert(&[row])
                .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub async fn entries(&self, id: RunId) -> Result<Vec<Entry>> {
        self.connection
            .table(self.settings.steps_table.as_str())
            .use_write_connection()
            .r#where("run_id", "=", id.to_string())
            .order_by_column("id", "asc")
            .get_rows()
            .await?
            .into_iter()
            .map(decode_entry)
            .collect()
    }

    pub async fn wait(&self, id: RunId, lease: &Lease, token: &str, number: u32) -> Result<Waited> {
        if number == 0 {
            return Err(fail("工作流恢复值从 1 开始编号"));
        }
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(Waited::Lost);
        }
        tx.table(self.settings.waits_table.as_str())
            .insert_or_ignore(&[Record::from([
                ("token".into(), token.into()),
                ("run_id".into(), key.as_str().into()),
            ])])
            .await?;
        let owner = tx
            .table(self.settings.waits_table.as_str())
            .r#where("token", "=", token)
            .lock_for_update()
            .first_row()
            .await?
            .ok_or_else(|| fail("工作流等待记录缺失"))?;
        require_token(&owner, token)?;
        let owner: RunId = text(&owner, "run_id")?.parse()?;
        if owner != id {
            tx.roll_back(None).await?;
            return Ok(Waited::Taken(owner));
        }
        let value = tx
            .table(self.settings.resumes_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .r#where("token", "=", token)
            .r#where("number", "=", i64::from(number))
            .first_row()
            .await?;
        let result = match value {
            Some(row) => {
                require_token(&row, token)?;
                Waited::Value(text(&row, "value")?.into())
            }
            None => Waited::Waiting,
        };
        let waiting = if matches!(result, Waited::Waiting) {
            i64::from(number).into()
        } else {
            Value::Null
        };
        tx.table(self.settings.waits_table.as_str())
            .r#where("token", "=", token)
            .r#where("run_id", "=", key.as_str())
            .update(Record::from([
                ("number".into(), waiting),
                ("resumed_at".into(), Value::Null),
            ]))
            .await?;
        tx.commit().await?;
        Ok(result)
    }

    pub async fn stop_waiting(&self, id: RunId, lease: &Lease, token: &str) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        let owner = tx
            .table(self.settings.waits_table.as_str())
            .r#where("token", "=", token)
            .r#where("run_id", "=", key.as_str())
            .lock_for_update()
            .first_row()
            .await?;
        if let Some(owner) = owner {
            require_token(&owner, token)?;
        } else {
            tx.commit().await?;
            return Ok(true);
        }
        tx.table(self.settings.waits_table.as_str())
            .r#where("token", "=", token)
            .r#where("run_id", "=", key.as_str())
            .update(Record::from([
                ("number".into(), Value::Null),
                ("resumed_at".into(), Value::Null),
            ]))
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn resume(&self, token: &str, value: String) -> Result<Delivery> {
        // 与等待和终态结算使用相同的运行锁顺序，串行分配恢复编号。
        let Some(row) = self
            .connection
            .table(self.settings.waits_table.as_str())
            .use_write_connection()
            .r#where("token", "=", token)
            .first_row()
            .await?
        else {
            return Ok(Delivery::NotFound);
        };
        if text(&row, "token")? != token {
            return Ok(Delivery::NotFound);
        }
        let key = text(&row, "run_id")?.to_owned();
        let mut tx = self.connection.begin_transaction().await?;
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .update(Record::from([("id".into(), key.as_str().into())]))
            .await?;
        let owner = tx
            .table(self.settings.waits_table.as_str())
            .r#where("token", "=", token)
            .lock_for_update()
            .first_row()
            .await?;
        let Some(owner) = owner else {
            tx.commit().await?;
            return Ok(Delivery::NotFound);
        };
        // 旧运行结束后令牌可以复用，本次通知不能跟随令牌转投新运行。
        if text(&owner, "run_id")? != key || text(&owner, "token")? != token {
            tx.roll_back(None).await?;
            return Ok(Delivery::NotFound);
        }
        let run = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .first_row()
            .await?
            .map(decode)
            .transpose()?;
        if run.is_none_or(|run| run.status.has_ended()) {
            tx.commit().await?;
            return Ok(Delivery::NotFound);
        }
        let last = tx
            .table(self.settings.resumes_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .r#where("token", "=", token)
            .order_by_desc("number")
            .first_row()
            .await?;
        let number = match last {
            Some(row) => {
                require_token(&row, token)?;
                integer(&row, "number")?
                    .checked_add(1)
                    .ok_or_else(|| fail("工作流恢复值编号溢出"))?
            }
            None => 1,
        };
        tx.table(self.settings.resumes_table.as_str())
            .insert(&[Record::from([
                ("run_id".into(), key.as_str().into()),
                ("token".into(), token.into()),
                ("number".into(), number.into()),
                ("value".into(), value.as_str().into()),
                ("created_at".into(), date(Timestamp::now())),
            ])])
            .await?;
        let due = !matches!(owner.get("number"), Some(Value::Null))
            && integer(&owner, "number")? <= number;
        if due {
            tx.table(self.settings.waits_table.as_str())
                .r#where("token", "=", token)
                .r#where("run_id", "=", key.as_str())
                .update(Record::from([(
                    "resumed_at".into(),
                    date(Timestamp::now()),
                )]))
                .await?;
        }
        tx.commit().await?;
        let id = key.parse()?;
        Ok(if due {
            Delivery::Due(id)
        } else {
            Delivery::Queued(id)
        })
    }

    pub async fn waiting(&self, token: &str) -> Result<Option<RunId>> {
        let row = self
            .connection
            .table(self.settings.waits_table.as_str())
            .use_write_connection()
            .r#where("token", "=", token)
            .where_not_null("number")
            .first_row()
            .await?;
        match row {
            Some(row) if text(&row, "token")? == token => Ok(Some(text(&row, "run_id")?.parse()?)),
            _ => Ok(None),
        }
    }

    pub async fn set_attributes(
        &self,
        id: RunId,
        lease: &Lease,
        attributes: BTreeMap<String, String>,
    ) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        tx.table(self.settings.attributes_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .delete()
            .await?;
        for (name, value) in attributes {
            tx.table(self.settings.attributes_table.as_str())
                .insert(&[Record::from([
                    ("run_id".into(), key.as_str().into()),
                    ("name".into(), name.into()),
                    ("value".into(), value.into()),
                ])])
                .await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    pub async fn renew(&self, id: RunId, lease: &Lease, duration: Duration) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .update({
                let until = Timestamp::now().checked_add(duration)?;
                Record::from([
                    ("leased_until".into(), date(until)),
                    ("lease_nanos".into(), subsecond(until).into()),
                ])
            })
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn release(
        &self,
        id: RunId,
        lease: &Lease,
        outcome: Outcome,
        now: Timestamp,
    ) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        let Some(row) = self.holding(&mut tx, &key, lease).await? else {
            tx.roll_back(None).await?;
            return Ok(false);
        };
        let mut run = decode(row)?;
        run.end(outcome, now);
        self.save_outcome(&mut tx, run).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn save_outcome(&self, tx: &mut Transaction, run: RunRecord) -> Result<()> {
        let key = run.id.to_string();
        let mut values = Record::from([
            ("status".into(), run.status.as_str().into()),
            ("wake_at".into(), run.wake_at.map_or(Value::Null, date)),
            ("wake_nanos".into(), run.wake_at.map_or(0, subsecond).into()),
            ("leased_until".into(), Value::Null),
            ("lease_nanos".into(), 0_i64.into()),
            ("lease_token".into(), Value::Null),
        ]);
        if run.status.has_ended() {
            values.extend(Record::from([
                ("input".into(), run.input.into()),
                ("context".into(), run.context.into()),
                ("output".into(), run.output.map_or(Value::Null, Value::from)),
                ("error".into(), run.error.map_or(Value::Null, Value::from)),
                (
                    "finished_at".into(),
                    run.finished_at.map_or(Value::Null, date),
                ),
                ("unique_key".into(), Value::Null),
            ]));
            tx.table(self.settings.waits_table.as_str())
                .r#where("run_id", "=", key.as_str())
                .delete()
                .await?;
            if run.status != Status::Failed || run.purge {
                tx.table(self.settings.resumes_table.as_str())
                    .r#where("run_id", "=", key.as_str())
                    .delete()
                    .await?;
            }
            if run.purge {
                tx.table(self.settings.steps_table.as_str())
                    .r#where("run_id", "=", key.as_str())
                    .update(Record::from([
                        ("output".into(), Value::Null),
                        ("error".into(), Value::Null),
                    ]))
                    .await?;
            }
        }
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .update(values)
            .await?;
        Ok(())
    }

    pub async fn cancel(&self, id: RunId, reason: Option<String>, now: Timestamp) -> Result<bool> {
        self.cancel_matching(id, reason, now, Filter::new(1)).await
    }

    async fn cancel_matching(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
        filter: Filter,
    ) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .update(Record::from([("id".into(), key.as_str().into())]))
            .await?;
        let row = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .lock_for_update()
            .first_row()
            .await?;
        let Some(mut run) = row
            .map(decode)
            .transpose()?
            .filter(|run| !run.status.has_ended())
        else {
            tx.roll_back(None).await?;
            return Ok(false);
        };
        // 与 set_attributes 共用运行行锁，确认期间状态或属性改变时不得误取消。
        if !filter.attributes.is_empty() {
            let attributes = tx
                .table(self.settings.attributes_table.as_str())
                .r#where("run_id", "=", key.as_str())
                .get_rows()
                .await?;
            run.attributes = read_attributes(attributes)?;
        }
        if !filter.matches(&run) {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        run.cancel(reason, now);
        self.save_outcome(&mut tx, run).await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn retry(&self, id: RunId, now: Timestamp) -> Result<bool> {
        let key = id.to_string();
        let mut tx = self.connection.begin_transaction().await?;
        let changed = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .r#where("status", "=", Status::Failed.as_str())
            .r#where("purge_data", "=", false)
            .update(Record::from([
                ("status".into(), Status::Pending.as_str().into()),
                ("error".into(), Value::Null),
                ("wake_at".into(), date(now)),
                ("wake_nanos".into(), subsecond(now).into()),
                ("finished_at".into(), Value::Null),
            ]))
            .await?;
        if changed == 0 {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        tx.table(self.settings.steps_table.as_str())
            .r#where("run_id", "=", key.as_str())
            .r#where("status", "=", EntryStatus::Failed.as_str())
            .delete()
            .await?;
        tx.commit().await?;
        Ok(true)
    }

    pub async fn list(&self, filter: Filter) -> Result<Vec<RunRecord>> {
        let mut query = self
            .connection
            .table(self.settings.runs_table.as_str())
            .use_write_connection();
        if let Some(status) = filter.status {
            query = query.r#where("status", "=", status.as_str());
        }
        if let Some(workflow) = filter.workflow {
            query = query
                .r#where("workflow", "=", &workflow)
                .where_exact_text("workflow", &workflow);
        }
        for (name, value) in filter.attributes {
            let mut attributes = self
                .connection
                .table(self.settings.attributes_table.as_str())
                .select(["run_id"])
                .r#where("name", "=", &name)
                .r#where("value", "=", &value)
                .where_exact_text("name", &name)
                .where_exact_text("value", &value);
            query = query.where_in_sub("id", &mut attributes)?;
        }
        let rows = query
            .order_by_desc("id")
            .limit(filter.limit as u64)
            .get_rows()
            .await?;
        self.select_runs(rows).await
    }

    async fn select_runs(&self, rows: Vec<Row>) -> Result<Vec<RunRecord>> {
        let mut runs = rows.into_iter().map(decode).collect::<Result<Vec<_>>>()?;
        for chunk in runs.chunks_mut(200) {
            let attributes = self
                .connection
                .table(self.settings.attributes_table.as_str())
                .use_write_connection()
                .where_in(
                    "run_id",
                    chunk
                        .iter()
                        .map(|run| Value::from(run.id.to_string()))
                        .collect(),
                )
                .get_rows()
                .await?;
            let mut by_id = chunk
                .iter_mut()
                .map(|run| (run.id, run))
                .collect::<BTreeMap<_, _>>();
            for attribute in attributes {
                let id: RunId = text(&attribute, "run_id")?.parse()?;
                if let Some(run) = by_id.get_mut(&id) {
                    run.attributes.insert(
                        text(&attribute, "name")?.into(),
                        text(&attribute, "value")?.into(),
                    );
                }
            }
        }
        Ok(runs)
    }

    pub async fn overdue(&self, now: Timestamp) -> Result<Vec<RunRecord>> {
        self.overdue_page(now, None, usize::MAX).await
    }

    pub async fn overdue_page(
        &self,
        now: Timestamp,
        after: Option<RunId>,
        limit: usize,
    ) -> Result<Vec<RunRecord>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let runs = || {
            let mut query = self
                .connection
                .table(self.settings.runs_table.as_str())
                .use_write_connection()
                .order_by_column("id", "asc");
            if let Some(id) = after {
                query = query.r#where("id", ">", id.to_string());
            }
            if limit != usize::MAX {
                query = query.limit(limit as u64);
            }
            query
        };
        let rows = runs()
            .where_nested(|eligible| {
                eligible
                    .where_nested(|query| {
                        query
                            .where_in(
                                "status",
                                vec![
                                    Status::Pending.as_str().into(),
                                    Status::Waiting.as_str().into(),
                                ],
                            )
                            .where_nested(|due| {
                                due.r#where("wake_at", "<", date(now)).or_where_nested(
                                    |same_second| {
                                        same_second.r#where("wake_at", "=", date(now)).r#where(
                                            "wake_nanos",
                                            "<=",
                                            subsecond(now),
                                        )
                                    },
                                )
                            })
                    })
                    .or_where_nested(|query| {
                        query
                            .r#where("status", "=", Status::Running.as_str())
                            .where_nested(|query| lease_available(query, Timestamp::now()))
                    })
            })
            .get_rows()
            .await?;
        let mut resumed = self
            .connection
            .table(self.settings.waits_table.as_str())
            .select(["run_id"])
            .where_not_null("number")
            .where_not_null("resumed_at");
        let resumed_rows = runs()
            .r#where("status", "=", Status::Waiting.as_str())
            .where_in_sub("id", &mut resumed)?
            .get_rows()
            .await?;
        let mut unique = BTreeMap::new();
        for row in rows.into_iter().chain(resumed_rows) {
            let id: RunId = text(&row, "id")?.parse()?;
            unique.insert(id, row);
        }
        self.select_runs(unique.into_values().take(limit).collect())
            .await
    }

    /// 按运行原子迁移已完成或取消的记录。失败记录仍留给人工重试。
    pub async fn archive_before(&self, before: Timestamp, limit: usize) -> Result<u64> {
        if !(1..=10000).contains(&limit) {
            return Err(fail("工作流归档批量必须为 1 到 10000"));
        }
        self.remove_before(before, Some(limit)).await
    }

    /// 读取归档的公开快照，不参与运行领取、恢复或重试。
    pub async fn archived(&self, id: RunId) -> Result<Option<RunInfo>> {
        let Some(row) = self
            .connection
            .table(ARCHIVE)
            .use_write_connection()
            .r#where("run_id", "=", id.to_string())
            .first_row()
            .await?
        else {
            return Ok(None);
        };
        let (version, run, entries): (u32, RunRecord, Vec<Entry>) =
            serde_json::from_str(text(&row, "snapshot")?)?;
        if version != 1
            || run.id != id
            || !matches!(run.status, Status::Completed | Status::Cancelled)
        {
            return Err(fail("工作流归档记录无效"));
        }
        Ok(Some(RunInfo::new(run, entries)))
    }

    pub async fn prune(&self, before: Timestamp) -> Result<u64> {
        self.remove_before(before, None).await
    }

    async fn remove_before(&self, before: Timestamp, archive: Option<usize>) -> Result<u64> {
        let mut deleted = 0;
        loop {
            let mut query = self
                .connection
                .table(self.settings.runs_table.as_str())
                .use_write_connection()
                .r#where("finished_at", "<", date(before))
                .order_by_column("finished_at", "asc")
                .order_by_column("id", "asc")
                .select(["id"]);
            if let Some(limit) = archive {
                query = query
                    .where_in(
                        "status",
                        vec![
                            Status::Completed.as_str().into(),
                            Status::Cancelled.as_str().into(),
                        ],
                    )
                    .limit(limit as u64);
            } else {
                query = query.limit(200);
            }
            let rows = query.get_rows().await?;
            if rows.is_empty() {
                return Ok(deleted);
            }
            for row in rows {
                let key = text(&row, "id")?;
                let mut tx = self.connection.begin_transaction().await?;
                tx.table(self.settings.runs_table.as_str())
                    .r#where("id", "=", key)
                    .update(Record::from([("id".into(), key.into())]))
                    .await?;
                let eligible = tx
                    .table(self.settings.runs_table.as_str())
                    .r#where("id", "=", key)
                    .r#where("finished_at", "<", date(before))
                    .lock_for_update()
                    .first_row()
                    .await?;
                let Some(eligible) = eligible else {
                    tx.roll_back(None).await?;
                    continue;
                };
                if archive.is_some() {
                    let mut run = decode(eligible)?;
                    if !matches!(run.status, Status::Completed | Status::Cancelled) {
                        tx.roll_back(None).await?;
                        continue;
                    }
                    run.attributes = read_attributes(
                        tx.table(self.settings.attributes_table.as_str())
                            .r#where("run_id", "=", key)
                            .get_rows()
                            .await?,
                    )?;
                    let steps = tx
                        .table(self.settings.steps_table.as_str())
                        .r#where("run_id", "=", key)
                        .order_by_column("id", "asc")
                        .get_rows()
                        .await?
                        .into_iter()
                        .map(decode_entry)
                        .collect::<Result<Vec<_>>>()?;
                    let snapshot = serde_json::to_string(&(1u32, run, steps))?;
                    tx.table(ARCHIVE)
                        .insert(&[Record::from([
                            ("run_id".into(), key.into()),
                            ("snapshot".into(), snapshot.clone().into()),
                        ])])
                        .await?;
                    let stored = tx
                        .table(ARCHIVE)
                        .r#where("run_id", "=", key)
                        .first_row()
                        .await?
                        .ok_or_else(|| fail("工作流归档未写入"))?;
                    if text(&stored, "snapshot")? != snapshot {
                        return Err(fail("工作流归档写入不完整"));
                    }
                }
                for table in [
                    &self.settings.steps_table,
                    &self.settings.attributes_table,
                    &self.settings.waits_table,
                    &self.settings.resumes_table,
                ] {
                    tx.table(table.as_str())
                        .r#where("run_id", "=", key)
                        .delete()
                        .await?;
                }
                deleted += tx
                    .table(self.settings.runs_table.as_str())
                    .r#where("id", "=", key)
                    .delete()
                    .await?;
                tx.commit().await?;
            }
            if archive.is_some() {
                return Ok(deleted);
            }
        }
    }
}

impl super::Store for DatabaseStore {
    async fn create(&self, input: NewRun) -> Result<Created> {
        DatabaseStore::create(self, input).await
    }

    async fn claim(&self, id: RunId, duration: Duration) -> Result<Claim> {
        DatabaseStore::claim(self, id, duration).await
    }

    async fn claim_for(
        &self,
        id: RunId,
        duration: Duration,
        scheduled_for: Option<Timestamp>,
    ) -> Result<Claim> {
        self.claim_matching(id, duration, scheduled_for).await
    }

    async fn record(&self, id: RunId, lease: &Lease, entry: Entry) -> Result<bool> {
        DatabaseStore::record(self, id, lease, entry).await
    }

    async fn wait(&self, id: RunId, lease: &Lease, token: &str, number: u32) -> Result<Waited> {
        DatabaseStore::wait(self, id, lease, token, number).await
    }

    async fn stop_waiting(&self, id: RunId, lease: &Lease, token: &str) -> Result<bool> {
        DatabaseStore::stop_waiting(self, id, lease, token).await
    }

    async fn resume(&self, token: &str, value: String) -> Result<Delivery> {
        DatabaseStore::resume(self, token, value).await
    }

    async fn waiting(&self, token: &str) -> Result<Option<RunId>> {
        DatabaseStore::waiting(self, token).await
    }

    async fn set_attributes(
        &self,
        id: RunId,
        lease: &Lease,
        attributes: BTreeMap<String, String>,
    ) -> Result<bool> {
        DatabaseStore::set_attributes(self, id, lease, attributes).await
    }

    async fn renew(&self, id: RunId, lease: &Lease, duration: Duration) -> Result<bool> {
        DatabaseStore::renew(self, id, lease, duration).await
    }

    async fn release(
        &self,
        id: RunId,
        lease: &Lease,
        outcome: Outcome,
        now: Timestamp,
    ) -> Result<bool> {
        DatabaseStore::release(self, id, lease, outcome, now).await
    }

    async fn find(&self, id: RunId) -> Result<Option<RunRecord>> {
        DatabaseStore::find(self, id).await
    }

    async fn entries(&self, id: RunId) -> Result<Vec<Entry>> {
        DatabaseStore::entries(self, id).await
    }

    async fn list(&self, filter: Filter) -> Result<Vec<RunRecord>> {
        DatabaseStore::list(self, filter).await
    }

    async fn cancel(&self, id: RunId, reason: Option<String>, now: Timestamp) -> Result<bool> {
        DatabaseStore::cancel(self, id, reason, now).await
    }

    async fn cancel_matching(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
        filter: Filter,
    ) -> Result<bool> {
        DatabaseStore::cancel_matching(self, id, reason, now, filter).await
    }

    async fn retry(&self, id: RunId, now: Timestamp) -> Result<bool> {
        DatabaseStore::retry(self, id, now).await
    }

    async fn overdue(&self, now: Timestamp) -> Result<Vec<RunRecord>> {
        DatabaseStore::overdue(self, now).await
    }

    async fn overdue_page(
        &self,
        now: Timestamp,
        after: Option<RunId>,
        limit: usize,
    ) -> Result<Vec<RunRecord>> {
        DatabaseStore::overdue_page(self, now, after, limit).await
    }

    async fn prune(&self, before: Timestamp) -> Result<u64> {
        DatabaseStore::prune(self, before).await
    }
}

// 数据库排序规则可能忽略大小写或尾部空格，不能据此合并两个收件箱。
fn require_token(row: &Row, token: &str) -> Result<()> {
    if text(row, "token")? != token {
        return Err(fail("工作流令牌在当前数据库排序规则下发生冲突"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/unit/workflow/store/lease.rs"]
mod lease_tests;

fn lease_available(query: Conditions, now: Timestamp) -> Conditions {
    query
        .where_null("leased_until")
        .or_where("leased_until", "<", date(now))
        .or_where_nested(|same_second| {
            same_second.r#where("leased_until", "=", date(now)).r#where(
                "lease_nanos",
                "<=",
                subsecond(now),
            )
        })
}

// 三种驱动的时间列精度不同，秒内部分单独保存。
fn subsecond(value: Timestamp) -> i64 {
    i64::from(value.subsec_nanosecond().rem_euclid(1_000_000_000))
}

fn wake_time(row: &Row) -> Result<Option<Timestamp>> {
    let Some(seconds) = timestamp(row, "wake_at")? else {
        return Ok(None);
    };
    let nanos = integer(row, "wake_nanos")?;
    if !(0..1_000_000_000).contains(&nanos) {
        return Err(fail("工作流唤醒时间的纳秒部分无效"));
    }
    Ok(Some(
        seconds.checked_add(Duration::from_nanos(nanos as u64))?,
    ))
}

fn date(value: Timestamp) -> Value {
    value
        .to_zoned(TimeZone::UTC)
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
        .into()
}

fn text<'a>(row: &'a Row, key: &str) -> Result<&'a str> {
    match row.get(key) {
        Some(Value::Text(value)) => Ok(value),
        _ => Err(fail(format!("无效的工作流列 {key}"))),
    }
}

fn optional_text(row: &Row, key: &str) -> Result<Option<String>> {
    match row.get(key) {
        Some(Value::Null) => Ok(None),
        _ => Ok(Some(text(row, key)?.into())),
    }
}

fn integer(row: &Row, key: &str) -> Result<i64> {
    match row.get(key) {
        Some(Value::Integer(value)) => Ok(*value),
        Some(Value::Unsigned(value)) => Ok(i64::try_from(*value)?),
        _ => Err(fail(format!("无效的工作流整数列 {key}"))),
    }
}

fn timestamp(row: &Row, key: &str) -> Result<Option<Timestamp>> {
    optional_text(row, key)?
        .map(|value| {
            let time: Timestamp = if let Ok(time) = value.parse() {
                time
            } else {
                format!("{}Z", value.replace(' ', "T")).parse()?
            };
            Ok(time)
        })
        .transpose()
}

fn required_timestamp(row: &Row, key: &str) -> Result<Timestamp> {
    timestamp(row, key)?.ok_or_else(|| fail(format!("工作流时间 {key} 缺失")))
}

fn decode(row: Row) -> Result<RunRecord> {
    let purge = match row.get("purge_data") {
        Some(Value::Bool(value)) => *value,
        Some(Value::Integer(value)) => *value != 0,
        Some(Value::Unsigned(value)) => *value != 0,
        _ => return Err(fail("无效的工作流清除状态")),
    };
    Ok(RunRecord {
        id: text(&row, "id")?.parse()?,
        workflow: text(&row, "workflow")?.into(),
        input: text(&row, "input")?.into(),
        context: text(&row, "context")?.into(),
        connection: text(&row, "connection")?.into(),
        queue: text(&row, "queue")?.into(),
        status: Status::from_name(text(&row, "status")?)
            .ok_or_else(|| fail("无效的工作流运行状态"))?,
        output: optional_text(&row, "output")?,
        error: optional_text(&row, "error")?,
        wake_at: wake_time(&row)?,
        created_at: required_timestamp(&row, "created_at")?,
        finished_at: timestamp(&row, "finished_at")?,
        attributes: BTreeMap::new(),
        purge,
    })
}

fn decode_entry(row: Row) -> Result<super::Entry> {
    let tries = match row.get("tries") {
        Some(Value::Integer(value)) => u32::try_from(*value)?,
        Some(Value::Unsigned(value)) => u32::try_from(*value)?,
        _ => return Err(fail("无效的工作流尝试次数")),
    };
    Ok(super::Entry {
        kind: super::Kind::from_name(text(&row, "kind")?)
            .ok_or_else(|| fail("无效的工作流步骤类型"))?,
        name: text(&row, "name")?.into(),
        status: super::EntryStatus::from_name(text(&row, "status")?)
            .ok_or_else(|| fail("无效的工作流步骤状态"))?,
        tries,
        output: optional_text(&row, "output")?,
        error: optional_text(&row, "error")?,
        wake_at: wake_time(&row)?,
        started_at: required_timestamp(&row, "started_at")?,
        finished_at: timestamp(&row, "finished_at")?,
    })
}

fn read_attributes(rows: Vec<Row>) -> Result<BTreeMap<String, String>> {
    rows.iter()
        .map(|row| Ok((text(row, "name")?.into(), text(row, "value")?.into())))
        .collect()
}
