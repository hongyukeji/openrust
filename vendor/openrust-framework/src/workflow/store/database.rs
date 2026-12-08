use std::{collections::BTreeMap, time::Duration};

use jiff::{Timestamp, tz::TimeZone};

use super::{Claim, Created, Delivery, Entry, Lease, NewRun, Outcome, RunRecord, Waited};
use crate::workflow::{RunId, Status};
use crate::{
    Result,
    config::workflow::DatabaseStore as Settings,
    database::{Connection, Row, Transaction, Value, query::Record},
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
            ("created_at".into(), date(input.created_at)),
            (
                "unique_key".into(),
                input.unique.as_deref().map_or(Value::Null, Value::from),
            ),
            ("purge_data".into(), input.purge.into()),
        ]);
        let inserted = tx
            .table(self.settings.runs_table.as_str())
            .insert_or_ignore(&[row])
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
                Some(row) => Ok(Created::Existing(text(&row, "id")?.parse()?)),
                None => Err(fail("无法保存工作流运行")),
            };
        }
        for token in input.tokens {
            let added = tx
                .table(self.settings.waits_table.as_str())
                .insert_or_ignore(&[Record::from([
                    ("token".into(), token.as_str().into()),
                    ("run_id".into(), id.as_str().into()),
                ])])
                .await?;
            if added == 0 {
                let owner = tx
                    .table(self.settings.waits_table.as_str())
                    .r#where("token", "=", &token)
                    .lock_for_update()
                    .first_row()
                    .await?
                    .ok_or_else(|| fail("无法读取工作流等待所有者"))?;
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
        let now = Timestamp::now();
        let until = lease_deadline(now, duration)?;
        let key = id.to_string();
        let lease = Lease::generate();
        let mut tx = self.connection.begin_transaction().await?;
        let changed = tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .where_in(
                "status",
                [Status::Pending, Status::Running, Status::Waiting]
                    .into_iter()
                    .map(|status| status.as_str().into())
                    .collect(),
            )
            .where_nested(|query| {
                query
                    .where_null("leased_until")
                    .or_where("leased_until", "<=", date(now))
            })
            .update(Record::from([
                ("status".into(), Status::Running.as_str().into()),
                ("leased_until".into(), date(until)),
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
            .r#where("lease_token", "=", lease.as_str())
            .update(Record::from([(
                "lease_token".into(),
                lease.as_str().into(),
            )]))
            .await?;
        Ok(tx
            .table(self.settings.runs_table.as_str())
            .r#where("id", "=", key)
            .r#where("status", "=", Status::Running.as_str())
            .r#where("lease_token", "=", lease.as_str())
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
                "finished_at".into(),
                entry.finished_at.map_or(Value::Null, date),
            ),
        ]);
        if existing.is_some() {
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
            Some(row) => Waited::Value(text(&row, "value")?.into()),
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
        for _ in 0..10 {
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
            if text(&owner, "run_id")? != key {
                tx.roll_back(None).await?;
                continue;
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
                Some(row) => integer(&row, "number")?
                    .checked_add(1)
                    .ok_or_else(|| fail("工作流恢复值编号溢出"))?,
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
            return Ok(if due {
                Delivery::Due(id)
            } else {
                Delivery::Queued(id)
            });
        }
        Err(fail("工作流 token 所有权变更过于频繁"))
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
        row.map(|row| Ok(text(&row, "run_id")?.parse()?))
            .transpose()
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
        let until = lease_deadline(Timestamp::now(), duration)?;
        let mut tx = self.connection.begin_transaction().await?;
        if self.holding(&mut tx, &key, lease).await?.is_none() {
            tx.roll_back(None).await?;
            return Ok(false);
        }
        tx.table(self.settings.runs_table.as_str())
            .r#where("id", "=", key.as_str())
            .update(Record::from([("leased_until".into(), date(until))]))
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
        let mut values = Record::from([
            ("status".into(), run.status.as_str().into()),
            ("wake_at".into(), run.wake_at.map_or(Value::Null, date)),
            ("leased_until".into(), Value::Null),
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
        tx.commit().await?;
        Ok(true)
    }
}

fn lease_deadline(now: Timestamp, duration: Duration) -> Result<Timestamp> {
    let elapsed = i64::try_from(duration.as_secs()).map_err(|_| fail("工作流租期过长"))?;
    Ok(now.checked_add(jiff::SignedDuration::from_secs(
        elapsed.saturating_add(i64::from(duration.subsec_nanos() > 0)),
    ))?)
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
        wake_at: timestamp(&row, "wake_at")?,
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
        wake_at: timestamp(&row, "wake_at")?,
        started_at: required_timestamp(&row, "started_at")?,
        finished_at: timestamp(&row, "finished_at")?,
    })
}

fn read_attributes(rows: Vec<Row>) -> Result<BTreeMap<String, String>> {
    rows.iter()
        .map(|row| Ok((text(row, "name")?.into(), text(row, "value")?.into())))
        .collect()
}
