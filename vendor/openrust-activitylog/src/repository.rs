use crate::{Activity, ActivityRecord, Error, IntoLogName, Result, Subject};
use openrust::database::{Connection, DatabaseError, DatabaseResult, Row, Transaction, Value};
use std::collections::BTreeMap;

// 保留 Redaction 的既有公开导出，策略实现归日志准备模块。
pub use crate::preparation::Redaction;

#[derive(Clone)]
pub struct ActivityRepository {
    connection: Connection,
    table: &'static str,
    model: std::sync::Arc<crate::models::ActivityModel>,
    policy: Option<Redaction>,
    enabled: bool,
    pub(crate) default_log_name: Option<String>,
    pub(crate) default_except_attributes: Vec<String>,
}
impl ActivityRepository {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            table: "activity_log",
            model: std::sync::Arc::new(
                crate::models::ActivityModel::of::<crate::models::Activity>(),
            ),
            policy: None,
            enabled: true,
            default_log_name: Some("default".into()),
            default_except_attributes: Vec::new(),
        }
    }
    pub fn with_activity_model<M: openrust::database::eloquent::Model>(self) -> Self {
        self.with_model(std::sync::Arc::new(crate::models::ActivityModel::of::<M>()))
    }
    pub(crate) fn with_model(
        mut self,
        model: std::sync::Arc<crate::models::ActivityModel>,
    ) -> Self {
        self.table = model.table;
        self.model = model;
        self
    }
    pub fn with_default_except_attributes(mut self, names: Vec<String>) -> Self {
        self.default_except_attributes = names;
        self
    }
    pub fn with_default_log_name(mut self, name: impl IntoLogName) -> Self {
        self.default_log_name = name.into_log_name();
        self
    }
    pub(crate) fn uses_connection(&self, connection: &Connection) -> bool {
        self.connection.get_name() == connection.get_name()
            && self.connection.get_database_name() == connection.get_database_name()
    }
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }
    pub fn with_redaction(mut self, policy: Redaction) -> Self {
        self.policy = Some(policy);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn prepare(&self, activity: Activity) -> Result<Option<PreparedActivity>> {
        let Some(record) =
            crate::preparation::prepare(activity, self.enabled, self.policy.as_ref())?
        else {
            return Ok(None);
        };
        sql_timestamp(record.created_at)?;
        Ok(Some(PreparedActivity(record, self.model.clone())))
    }

    pub async fn log(&self, activity: Activity) -> Result<Option<ActivityRecord>> {
        let Some(prepared) = self.prepare(activity)? else {
            return Ok(None);
        };
        self.save_prepared(prepared).await.map(Some)
    }
    pub(crate) async fn insert_buffered(&self, records: Vec<PreparedActivity>) -> Result<()> {
        let rows: Vec<_> = records.iter().map(PreparedActivity::row).collect();
        let table = self.table;
        self.connection
            .transaction(async move |tx| tx.table(table).insert(&rows).await.map(|_| ()))
            .await
            .map_err(Into::into)
    }
    pub(crate) async fn save_prepared(&self, prepared: PreparedActivity) -> Result<ActivityRecord> {
        (prepared.1.save)(&self.connection, &prepared)
            .await
            .map_err(Into::into)
    }
    /// The supplied transaction selects the database. Prepare before mutating business data.
    pub async fn log_in(
        &self,
        tx: &mut Transaction,
        activity: Activity,
    ) -> DatabaseResult<Option<ActivityRecord>> {
        let prepared = self
            .prepare(activity)
            .map_err(|_| DatabaseError::InvalidConfiguration("Invalid activity"))?;
        match prepared {
            None => Ok(None),
            Some(record) => record.log_in(tx).await.map(Some),
        }
    }
    pub fn query(&self) -> ActivityQuery {
        ActivityQuery {
            connection: self.connection.clone(),
            table: self.table,
            filters: Vec::new(),
            log_groups: Vec::new(),
            causer_groups: Vec::new(),
            references: Vec::new(),
            dates: Vec::new(),
            properties: Vec::new(),
            after: None,
            limit: 50,
        }
    }
    pub(crate) async fn delete_old_activities(
        &self,
        before: i64,
        log_name: Option<&str>,
    ) -> Result<u64> {
        let mut query =
            self.connection
                .table(self.table)
                .r#where("created_at", "<", sql_timestamp(before)?);
        if let Some(name) = log_name {
            query = query.where_exact_text("log_name", name);
        }
        query.delete().await.map_err(Into::into)
    }
    /// Deletes one bounded batch strictly before the UTC cutoff, sharing a transaction.
    pub async fn clean_before(&self, before: i64, limit: u64) -> Result<u64> {
        if before < 0
            || before > jiff::Timestamp::now().as_millisecond()
            || !(1..=1000).contains(&limit)
        {
            return Err(Error::InvalidActivity);
        }
        let connection = self.connection.clone();
        let table = self.table;
        let before = sql_timestamp(before)?;
        connection
            .transaction_boxed(
                move |tx| {
                    let before = before.clone();
                    Box::pin(async move {
                        let ids: Vec<Value> = tx
                            .table(table)
                            .r#where("created_at", "<", before.clone())
                            .order_by_column("created_at", "asc")
                            .limit(limit)
                            .get_rows()
                            .await?
                            .into_iter()
                            .filter_map(|row| row.get("id").cloned())
                            .collect();
                        if ids.is_empty() {
                            return Ok(0);
                        }
                        tx.table(table)
                            .where_in("id", ids)
                            .r#where("created_at", "<", before.clone())
                            .delete()
                            .await
                    })
                },
                1,
            )
            .await
            .map_err(Into::into)
    }
}
#[derive(Clone)]
pub struct PreparedActivity(ActivityRecord, std::sync::Arc<crate::models::ActivityModel>);
impl PreparedActivity {
    pub fn record(&self) -> &ActivityRecord {
        &self.0
    }
    pub async fn log_in(&self, tx: &mut Transaction) -> DatabaseResult<ActivityRecord> {
        (self.1.save_in)(self, tx).await
    }
    pub(crate) fn row(&self) -> BTreeMap<String, Value> {
        let r = &self.0;
        let optional = |s: &Option<String>| s.clone().map_or(Value::Null, Into::into);
        let subject = |s: &Option<Subject>, kind: bool| {
            s.as_ref().map_or(Value::Null, |s| {
                if kind {
                    s.kind.clone().into()
                } else {
                    s.id.clone().into()
                }
            })
        };
        [
            ("log_name", optional(&r.log_name)),
            ("description", r.description.clone().into()),
            ("event", optional(&r.event)),
            ("subject_type", subject(&r.subject, true)),
            ("subject_id", subject(&r.subject, false)),
            ("causer_type", subject(&r.causer, true)),
            ("causer_id", subject(&r.causer, false)),
            ("request_id", optional(&r.request_id)),
            ("properties", Value::Json(r.properties.clone())),
            (
                "attribute_changes",
                Value::Json(r.attribute_changes.clone()),
            ),
            (
                "created_at",
                sql_timestamp(r.created_at)
                    .expect("validated timestamp")
                    .into(),
            ),
            (
                "updated_at",
                sql_timestamp(r.created_at)
                    .expect("validated timestamp")
                    .into(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect()
    }
}
#[derive(Clone)]
struct SubjectReference {
    kind: String,
    log: String,
    event: String,
}

#[derive(Clone)]
pub struct ActivityQuery {
    connection: Connection,
    table: &'static str,
    filters: Vec<(&'static str, String)>,
    log_groups: Vec<Vec<String>>,
    causer_groups: Vec<Vec<i64>>,
    references: Vec<(SubjectReference, bool)>,
    dates: Vec<(&'static str, String)>,
    properties: Vec<(String, serde_json::Value)>,
    after: Option<i64>,
    limit: u64,
}
impl ActivityQuery {
    pub fn in_log(self, name: impl Into<String>) -> Self {
        self.in_logs([name])
    }
    pub fn in_logs(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.log_groups
            .push(names.into_iter().map(Into::into).collect());
        self
    }
    pub fn for_event(mut self, event: impl Into<String>) -> Self {
        self.filters.push(("event", event.into()));
        self
    }
    /// 使用 UTC Unix 毫秒，包含起点。活动表精度为秒，仅接受整秒边界。
    pub fn created_from(mut self, milliseconds: i64) -> Result<Self> {
        if milliseconds % 1000 != 0 {
            return Err(Error::InvalidActivity);
        }
        self.dates.push((">=", sql_timestamp(milliseconds)?));
        Ok(self)
    }
    /// 使用 UTC Unix 毫秒，不含终点。
    pub fn created_before(mut self, milliseconds: i64) -> Result<Self> {
        if milliseconds % 1000 != 0 {
            return Err(Error::InvalidActivity);
        }
        self.dates.push(("<", sql_timestamp(milliseconds)?));
        Ok(self)
    }
    /// 使用数据库 JSON 包含条件筛选一级属性。
    pub fn where_property_contains(mut self, key: &str, value: serde_json::Value) -> Result<Self> {
        if key.is_empty()
            || key.len() > 64
            || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(Error::InvalidActivity);
        }
        self.properties.push((format!("properties->{key}"), value));
        Ok(self)
    }
    pub fn for_subject(mut self, subject: &Subject) -> Self {
        self.filters.push(("subject_type", subject.kind.clone()));
        self.filters.push(("subject_id", subject.id.clone()));
        self
    }
    pub fn caused_by(mut self, subject: &Subject) -> Self {
        self.filters.push(("causer_type", subject.kind.clone()));
        self.filters.push(("causer_id", subject.id.clone()));
        self
    }
    /// 按一组数字身份筛选全部活动，空集合没有匹配项。多次调用取交集。
    pub fn caused_by_any(mut self, kind: &str, ids: Vec<i64>) -> Result<Self> {
        if ids.len() > 1000 || ids.iter().any(|id| *id <= 0) {
            return Err(Error::InvalidActivity);
        }
        if !crate::activity::label(kind, 255) {
            return Err(Error::InvalidActivity);
        }
        self.filters.push(("causer_type", kind.to_owned()));
        self.causer_groups.push(ids);
        Ok(self)
    }
    /// 按后续日志是否引用当前活动筛选。引用使用活动的数字主键，筛选早于游标分页。
    pub fn where_referenced_by(
        mut self,
        kind: &str,
        log: &str,
        event: &str,
        exists: bool,
    ) -> Result<Self> {
        if ![kind, log, event]
            .into_iter()
            .all(|v| crate::activity::label(v, 255))
        {
            return Err(Error::InvalidActivity);
        }
        self.references.push((
            SubjectReference {
                kind: kind.into(),
                log: log.into(),
                event: event.into(),
            },
            exists,
        ));
        Ok(self)
    }

    pub fn for_request(mut self, id: impl Into<String>) -> Self {
        self.filters.push(("request_id", id.into()));
        self
    }
    /// Descending numeric cursor returned by the preceding page; no total-count scan.
    pub fn before(mut self, id: i64) -> Self {
        self.after = Some(id);
        self
    }
    pub fn limit(mut self, limit: u64) -> Self {
        self.limit = limit;
        self
    }
    pub async fn get(self) -> Result<Vec<ActivityRecord>> {
        self.fetch(None).await
    }

    /// 按操作人取筛选范围内编号最大的记录，按编号倒序应用查询上限。
    pub async fn latest_per_causer(self, kind: &str, ids: &[i64]) -> Result<Vec<ActivityRecord>> {
        self.latest_per("causer_type", "causer_id", kind, ids).await
    }

    /// 按目标取最新记录，供列表批量加载关联状态。
    pub async fn latest_per_subject(self, kind: &str, ids: &[i64]) -> Result<Vec<ActivityRecord>> {
        self.latest_per("subject_type", "subject_id", kind, ids)
            .await
    }

    async fn latest_per(
        self,
        kind_column: &str,
        id_column: &str,
        kind: &str,
        ids: &[i64],
    ) -> Result<Vec<ActivityRecord>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        if ids.len() > 1000 || ids.iter().any(|id| *id <= 0) {
            return Err(Error::InvalidActivity);
        }
        Subject::new(kind, ids[0].to_string())?;
        self.fetch(Some((kind_column, id_column, kind, ids))).await
    }

    async fn fetch(self, group: Option<(&str, &str, &str, &[i64])>) -> Result<Vec<ActivityRecord>> {
        if !(1..=1000).contains(&self.limit) {
            return Err(Error::InvalidActivity);
        }
        let mut query = self.connection.table(self.table);
        for (operator, date) in self.dates {
            query = query.r#where("created_at", operator, date);
        }
        for (key, value) in self.properties {
            query = query.where_json_contains(&key, value);
        }
        for (column, value) in self.filters {
            // 默认多态键是整数，应用也可使用文本或 UUID。PostgreSQL 不允许对整数使用 COLLATE。
            if self.connection.get_driver_name() == "pgsql"
                && matches!(column, "subject_id" | "causer_id")
            {
                // 保留默认数值索引的等值条件，再按文本精确匹配，避免自定义列的排序规则合并不同标识。
                if value.parse::<i64>().is_ok_and(|id| id.to_string() == value) {
                    query = query.r#where(column, "=", value.clone());
                }
                let exact = if column == "subject_id" {
                    r#"cast("subject_id" as text) collate "C" = ?"#
                } else {
                    r#"cast("causer_id" as text) collate "C" = ?"#
                };
                query = query.where_raw(exact, vec![value.into()]);
            } else {
                query = query.where_exact_text(column, &value);
            }
        }
        for ids in self.causer_groups {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            query = query.where_in(
                "causer_id",
                ids.into_iter()
                    .map(|id| Value::from(id.to_string()))
                    .collect(),
            );
        }
        for names in self.log_groups {
            query = query.where_in("log_name", names.into_iter().map(Value::from).collect());
        }
        if let Some(id) = self.after {
            if id <= 0 {
                return Err(Error::InvalidActivity);
            }
            query = query.r#where("id", "<", id);
        }
        if !self.references.is_empty() {
            query = query.from(format!("{} as original_activity", self.table));
        }
        for (reference, exists) in self.references {
            // 自定义多态键可以是任意文本。按原始编号的十进制表示匹配，避免隐式转数值或溢出。
            let id = query.get_grammar()?.column("original_activity.id")?;
            let same_id = match self.connection.get_driver_name() {
                "mysql" | "mariadb" => format!("cast(subject_id as binary) = cast({id} as binary)"),
                "pgsql" => format!(r#"cast(subject_id as text) collate "C" = cast({id} as text)"#),
                "sqlsrv" => {
                    format!("cast(subject_id as nvarchar(max)) = cast({id} as nvarchar(20))")
                }
                _ => format!("cast(subject_id as text) collate binary = cast({id} as text)"),
            };
            let mut matching = self
                .connection
                .table(format!("{} as related_activity", self.table))
                .where_exact_text("log_name", &reference.log)
                .where_exact_text("subject_type", &reference.kind)
                .where_exact_text("event", &reference.event)
                .where_raw(&same_id, vec![])
                .select(["subject_id"]);
            query = if exists {
                query.where_exists(&mut matching)?
            } else {
                query.where_not_exists(&mut matching)?
            };
        }
        if let Some((kind_column, id_column, kind, ids)) = group {
            let mut latest = query
                .where_exact_text(kind_column, kind)
                .where_in(
                    id_column,
                    ids.iter().map(|id| Value::from(id.to_string())).collect(),
                )
                .select_raw("MAX(id)", vec![])
                .group_by([id_column]);
            query = self
                .connection
                .table(self.table)
                .where_in_sub("id", &mut latest)?;
        }
        query
            .order_by_desc("id")
            .limit(self.limit)
            .get_rows()
            .await?
            .iter()
            .map(decode)
            .collect()
    }
}
fn decode(row: &Row) -> Result<ActivityRecord> {
    decode_attributes(&row.columns()?.iter().cloned().collect())
}
pub(crate) fn decode_attributes(row: &BTreeMap<String, Value>) -> Result<ActivityRecord> {
    let text = |key: &str| match row.get(key) {
        Some(Value::Text(v)) => Ok(v.clone()),
        _ => Err(Error::InvalidActivity),
    };
    let optional = |key: &str| match row.get(key) {
        Some(Value::Null) => Ok(None),
        Some(Value::Text(v)) => Ok(Some(v.clone())),
        _ => Err(Error::InvalidActivity),
    };
    let subject = |prefix: &str| -> Result<Option<Subject>> {
        match (
            optional(&format!("{prefix}_type"))?,
            match row.get(&format!("{prefix}_id")) {
                Some(Value::Null) => None,
                Some(Value::Text(value)) => Some(value.clone()),
                Some(Value::Integer(value)) => Some(value.to_string()),
                Some(Value::Unsigned(value)) => Some(value.to_string()),
                _ => return Err(Error::InvalidActivity),
            },
        ) {
            (None, None) => Ok(None),
            (Some(kind), Some(id)) => Subject::new(kind, id).map(Some),
            _ => Err(Error::InvalidActivity),
        }
    };
    Ok(ActivityRecord {
        id: row.get("id").map(record_id).transpose()?,
        log_name: optional("log_name")?,
        description: text("description")?,
        event: optional("event")?,
        subject: subject("subject")?,
        causer: subject("causer")?,
        request_id: optional("request_id")?,
        properties: json_column(row, "properties")?,
        attribute_changes: json_column(row, "attribute_changes")?,
        created_at: match row.get("created_at") {
            Some(Value::Text(value)) => format!("{}Z", value.replace(' ', "T"))
                .parse::<jiff::Timestamp>()
                .map_err(|_| Error::InvalidActivity)?
                .as_millisecond(),
            _ => return Err(Error::InvalidActivity),
        },
    })
}

fn record_id(value: &Value) -> Result<i64> {
    match value {
        Value::Integer(value) if *value > 0 => Ok(*value),
        Value::Unsigned(value) if *value > 0 => {
            i64::try_from(*value).map_err(|_| Error::InvalidActivity)
        }
        _ => Err(Error::InvalidActivity),
    }
}

fn sql_timestamp(milliseconds: i64) -> Result<String> {
    let timestamp =
        jiff::Timestamp::from_millisecond(milliseconds).map_err(|_| Error::InvalidActivity)?;
    Ok(timestamp
        .to_zoned(jiff::tz::TimeZone::UTC)
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string())
}
fn json_column(row: &BTreeMap<String, Value>, key: &str) -> Result<serde_json::Value> {
    match row.get(key) {
        Some(Value::Json(value)) => Ok(value.clone()),
        Some(Value::Text(value)) => serde_json::from_str(value).map_err(|_| Error::InvalidActivity),
        Some(Value::Null) => Ok(serde_json::json!({})),
        _ => Err(Error::InvalidActivity),
    }
}
