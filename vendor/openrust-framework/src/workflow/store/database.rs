use std::{collections::BTreeMap, time::Duration};

use jiff::{Timestamp, tz::TimeZone};

use super::{Claim, Created, Lease, NewRun, RunRecord};
use crate::workflow::{RunId, Status};
use crate::{
    Result,
    config::workflow::DatabaseStore as Settings,
    database::{Connection, Row, Value, query::Record},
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
        let elapsed = i64::try_from(duration.as_secs()).map_err(|_| fail("工作流租期过长"))?;
        let until = now.checked_add(jiff::SignedDuration::from_secs(
            elapsed.saturating_add(i64::from(duration.subsec_nanos() > 0)),
        ))?;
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
            .map(super::database::decode_entry)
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
