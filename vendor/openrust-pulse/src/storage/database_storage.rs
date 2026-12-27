use crate::{Entry, Error, Item, Result, pulse::unsigned_integer};
use indexmap::IndexMap;
use openrust::{
    contracts::config::Repository,
    database::{
        Connection, Value as Sql,
        query::{Builder, Expression, Record, UpsertUpdate},
    },
    support::{php_loose_string_equal, php_loose_string_numeric_bucket},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

type AggregateKey = (String, i64, i64, Vec<u8>);
type AggregateGroups = BTreeMap<String, IndexMap<AggregateKey, Record>>;
const DEFAULT_CHUNK: usize = 1000;
const DEFAULT_KEEP: i64 = 7 * 24 * 60 * 60;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum ValueKey<'a> {
    Exact(&'a [u8]),
    Numeric(u64),
}

impl<'a> ValueKey<'a> {
    fn candidate(key: &'a [u8]) -> Self {
        std::str::from_utf8(key)
            .ok()
            .and_then(php_loose_string_numeric_bucket)
            .map_or(Self::Exact(key), Self::Numeric)
    }

    fn matches_bytes(&self, left: &[u8], right: &[u8]) -> bool {
        left == right
            || (matches!(self, Self::Numeric(_))
                && php_loose_string_equal(
                    std::str::from_utf8(left).expect("数值候选使用 UTF-8"),
                    std::str::from_utf8(right).expect("数值候选使用 UTF-8"),
                ))
    }
}

pub struct DatabaseStorage {
    pub(super) connection: Connection,
    config: Option<Arc<dyn Repository>>,
    chunk: Option<usize>,
    keep: Option<i64>,
    pub(super) clock: Arc<dyn Fn() -> i64 + Send + Sync>,
}
impl DatabaseStorage {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            config: None,
            chunk: None,
            keep: None,
            clock: Arc::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64
            }),
        }
    }
    pub fn with_clock(mut self, clock: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.clock = Arc::new(clock);
        self
    }
    pub fn with_chunk(mut self, chunk: usize) -> Result<Self> {
        if chunk == 0 {
            return Err(Error::InvalidConfiguration(
                "storage.database.chunk must be positive".into(),
            ));
        }
        self.chunk = Some(chunk);
        Ok(self)
    }
    pub fn with_keep(mut self, seconds: i64) -> Self {
        self.keep = Some(seconds);
        self
    }

    pub(crate) fn with_runtime_config(mut self, config: Arc<dyn Repository>) -> Result<Self> {
        self.config = Some(config);
        self.chunk_size()?;
        self.retention_seconds()?;
        Ok(self)
    }

    fn chunk_size(&self) -> Result<usize> {
        if let Some(chunk) = self.chunk {
            return Ok(chunk);
        }
        let Some(config) = &self.config else {
            return Ok(DEFAULT_CHUNK);
        };
        let chunk = config
            .get("pulse.storage.database.chunk")
            .as_ref()
            .and_then(unsigned_integer)
            .filter(|size| *size > 0)
            .ok_or_else(|| {
                Error::InvalidConfiguration("storage.database.chunk must be positive".into())
            })?;
        usize::try_from(chunk).map_err(|_| Error::InvalidConfiguration("chunk overflow".into()))
    }

    fn retention_seconds(&self) -> Result<i64> {
        if let Some(keep) = self.keep {
            return Ok(keep);
        }
        let Some(keep) = self
            .config
            .as_ref()
            .and_then(|config| config.get("pulse.storage.trim.keep"))
            .filter(|value| !value.is_null())
        else {
            return Ok(DEFAULT_KEEP);
        };
        let text = keep.as_str().ok_or_else(|| {
            Error::InvalidConfiguration("retention must be a duration string".into())
        })?;
        let invalid = || Error::InvalidConfiguration("invalid retention duration".into());
        let span: jiff::Span = text.parse().map_err(|_| invalid())?;
        let seconds = span
            .total(jiff::SpanTotal::from(jiff::Unit::Second).days_are_24_hours())
            .map_err(|_| invalid())?;
        if seconds < 0.0 || !seconds.is_finite() || seconds > i64::MAX as f64 {
            return Err(invalid());
        }
        Ok(seconds as i64)
    }

    pub fn connection(&self) -> &Connection {
        &self.connection
    }
    pub(super) fn wrap(&self, identifier: &str) -> String {
        let quote = if self.connection.get_driver_name() == "mysql"
            || self.connection.get_driver_name() == "mariadb"
        {
            '`'
        } else {
            '"'
        };
        format!(
            "{quote}{}{quote}",
            identifier.replace(quote, &format!("{quote}{quote}"))
        )
    }
    fn key_hash(&self, key: &[u8], row: &mut Record) {
        if self.connection.get_driver_name() == "sqlite" {
            row.insert("key_hash".into(), format!("{:x}", md5::compute(key)).into());
        }
    }
    fn entry_key(entry: &Entry) -> Sql {
        match entry.non_utf8_key() {
            Some(key) => Sql::Bytes(key.to_vec()),
            None => Sql::Text(entry.key.clone()),
        }
    }
    fn value_key(key: &[u8]) -> Sql {
        match std::str::from_utf8(key) {
            Ok(key) => Sql::Text(key.to_owned()),
            Err(_) => Sql::Bytes(key.to_vec()),
        }
    }

    fn entry_row(&self, entry: &Entry) -> Record {
        let mut row = Record::from([
            ("timestamp".into(), entry.timestamp.into()),
            ("type".into(), entry.r#type.clone().into()),
            ("key".into(), Self::entry_key(entry)),
            (
                "value".into(),
                entry.value.map(Sql::Integer).unwrap_or(Sql::Null),
            ),
        ]);
        self.key_hash(entry.key_bytes(), &mut row);
        row
    }
    fn preaggregate(&self, items: &[Item]) -> BTreeMap<String, Vec<Record>> {
        let mut groups: AggregateGroups = BTreeMap::new();
        let now = (self.clock)();
        for item in items {
            let Item::Entry(entry) = item else { continue };
            for aggregate in entry.aggregations() {
                for period in [60i64, 360, 1440, 10080] {
                    if entry.timestamp < now - period * 60 {
                        continue;
                    }
                    let bucket = entry.timestamp.div_euclid(period) * period;
                    let key = (
                        entry.r#type.clone(),
                        period,
                        bucket,
                        entry.key_bytes().to_vec(),
                    );
                    let row = groups
                        .entry(aggregate.clone())
                        .or_default()
                        .entry(key)
                        .or_insert_with(|| {
                            let mut row = Record::from([
                                ("bucket".into(), bucket.into()),
                                ("period".into(), period.into()),
                                ("type".into(), entry.r#type.clone().into()),
                                ("aggregate".into(), aggregate.clone().into()),
                                ("key".into(), Self::entry_key(entry)),
                            ]);
                            self.key_hash(entry.key_bytes(), &mut row);
                            row
                        });
                    let previous = row.get("value").and_then(number);
                    let next = entry.value.map(|v| v as f64);
                    let count = row.get("count").and_then(number).unwrap_or(0.0);
                    let value = match aggregate.as_str() {
                        "count" => Some(previous.unwrap_or(0.0) + 1.0),
                        "sum" => Some(previous.unwrap_or(0.0) + next.unwrap_or(0.0)),
                        "min" => previous.map_or(next, |v| {
                            Some(if entry.value.is_none() {
                                0.0
                            } else {
                                v.min(next.unwrap_or(0.0))
                            })
                        }),
                        "max" => previous.map_or(next, |v| {
                            Some(if entry.value.is_none() {
                                v
                            } else {
                                v.max(next.unwrap_or(0.0))
                            })
                        }),
                        "avg" => {
                            row.insert("count".into(), Sql::Integer(count as i64 + 1));
                            previous.map_or(next, |v| {
                                Some((v * count + next.unwrap_or(0.0)) / (count + 1.0))
                            })
                        }
                        _ => unreachable!("Entry validates aggregation names"),
                    };
                    row.insert("value".into(), value.map(Sql::Real).unwrap_or(Sql::Null));
                }
            }
        }
        groups
            .into_iter()
            .map(|(key, rows)| (key, rows.into_values().collect()))
            .collect()
    }
    fn assignments(&self, aggregate: &str) -> Vec<UpsertUpdate<'static>> {
        let mysql = matches!(self.connection.get_driver_name(), "mysql" | "mariadb");
        let alias = mysql
            && self
                .connection
                .get_config("use_upsert_alias")
                .and_then(|v| v.as_bool())
                == Some(true);
        let table = self.wrap(&format!(
            "{}pulse_aggregates",
            self.connection.get_table_prefix()
        ));
        let current = |c: &str| {
            if mysql && !alias {
                self.wrap(c)
            } else {
                format!("{table}.{}", self.wrap(c))
            }
        };
        let inserted = |c: &str| {
            if alias {
                format!("{}.{}", self.wrap("orm_upsert_alias"), self.wrap(c))
            } else if mysql {
                format!("values({})", self.wrap(c))
            } else {
                format!("{}.{}", self.wrap("excluded"), self.wrap(c))
            }
        };
        let v = current("value");
        let n = inserted("value");
        let expression = match aggregate {
            "count" | "sum" => format!("{v} + {n}"),
            "min" => format!(
                "{}({v}, {n})",
                if self.connection.get_driver_name() == "sqlite" {
                    "min"
                } else {
                    "least"
                }
            ),
            "max" => format!(
                "{}({v}, {n})",
                if self.connection.get_driver_name() == "sqlite" {
                    "max"
                } else {
                    "greatest"
                }
            ),
            "avg" => format!(
                "({v} * {} + ({n} * {})) / ({} + {})",
                current("count"),
                inserted("count"),
                current("count"),
                inserted("count")
            ),
            _ => unreachable!(),
        };
        let mut assignments = vec![UpsertUpdate::Expression(
            "value",
            Expression::new(expression),
        )];
        if aggregate == "avg" {
            assignments.push(UpsertUpdate::Expression(
                "count",
                Expression::new(format!("{} + {}", current("count"), inserted("count"))),
            ));
        }
        assignments
    }
    pub async fn store(&self, items: &[Item]) -> Result<()> {
        self.store_items(items, None).await
    }

    async fn store_items(&self, items: &[Item], batch: Option<(Arc<str>, i64)>) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let chunk = self.chunk_size()?;
        let entries: Vec<_> = items
            .iter()
            .filter_map(|i| match i {
                Item::Entry(e) if !e.is_only_buckets() => Some(self.entry_row(e)),
                _ => None,
            })
            .collect();
        let mut values = Vec::new();
        let mut retained = HashMap::<_, Vec<_>>::new();
        // 上游倒序进行宽松比较，只用已经保留的项判断重复。
        for item in items.iter().rev() {
            let (kind, key, value, timestamp) = match item {
                Item::Value(value) => (
                    value.r#type.as_str(),
                    value.key.as_bytes(),
                    value.value.as_str(),
                    value.timestamp,
                ),
                Item::ByteValue(value) => (
                    value.r#type.as_str(),
                    value.key.as_slice(),
                    value.value.as_str(),
                    value.timestamp,
                ),
                Item::Entry(_) => continue,
            };
            let kind_candidate = ValueKey::candidate(kind.as_bytes());
            let key_candidate = ValueKey::candidate(key);
            let candidates = retained.entry((kind_candidate, key_candidate)).or_default();
            if candidates.iter().any(|&(prior_kind, prior_key)| {
                kind_candidate.matches_bytes(kind.as_bytes(), prior_kind)
                    && key_candidate.matches_bytes(key, prior_key)
            }) {
                continue;
            }
            candidates.push((kind.as_bytes(), key));
            let mut row = Record::from([
                ("timestamp".into(), timestamp.into()),
                ("type".into(), kind.into()),
                ("key".into(), Self::value_key(key)),
                ("value".into(), value.into()),
            ]);
            self.key_hash(key, &mut row);
            values.push(row);
        }
        let aggregates = self.preaggregate(items);
        let updates: Vec<_> = aggregates
            .into_iter()
            .map(|(name, rows)| {
                let assignments = self.assignments(&name);
                (rows, assignments)
            })
            .collect();
        // 只在处理队列批次时清理凭据，并留出一天处理缓冲。
        let prune_before =
            (batch.is_some() && fastrand::u32(0..1000) == 0).then(|| (self.clock)() - 86_400);
        let entries = Arc::new(entries);
        let values = Arc::new(values);
        let updates = Arc::new(updates);
        self.connection
            .transaction_boxed(
                move |transaction| {
                    let batch = batch.clone();
                    let entries = entries.clone();
                    let values = values.clone();
                    let updates = updates.clone();
                    Box::pin(async move {
                        if let Some(before) = prune_before {
                            transaction
                                .table("pulse_ingest_batches")
                                .r#where("expires_at", "<=", before)
                                .delete()
                                .await?;
                        }
                        if let Some((id, expires_at)) = batch {
                            let inserted = transaction
                                .table("pulse_ingest_batches")
                                .insert_or_ignore(&[Record::from([
                                    ("id".into(), id.as_ref().into()),
                                    ("expires_at".into(), expires_at.into()),
                                ])])
                                .await?;
                            if inserted == 0 {
                                return Ok(());
                            }
                        }
                        for rows in entries.chunks(chunk) {
                            transaction
                                .table("pulse_entries")
                                .with_binary_text_column("key")
                                .insert(rows)
                                .await?;
                        }
                        for (rows, assignments) in updates.iter() {
                            for rows in rows.chunks(chunk) {
                                transaction
                                    .table("pulse_aggregates")
                                    .with_binary_text_column("key")
                                    .upsert_with(
                                        rows,
                                        &["bucket", "period", "type", "aggregate", "key_hash"],
                                        assignments,
                                    )
                                    .await?;
                            }
                        }
                        for rows in values.chunks(chunk) {
                            transaction
                                .table("pulse_values")
                                .with_binary_text_column("key")
                                .upsert(rows, &["type", "key_hash"], Some(&["timestamp", "value"]))
                                .await?;
                        }
                        Ok(())
                    })
                },
                3,
            )
            .await?;
        Ok(())
    }
    pub async fn purge(&self, types: Option<&[String]>) -> Result<()> {
        for table in ["pulse_values", "pulse_entries", "pulse_aggregates"] {
            let query = self.connection.table(table);
            if let Some(types) = types {
                query
                    .where_in("type", types.iter().cloned().map(Sql::Text).collect())
                    .delete()
                    .await?;
            } else {
                query.truncate().await?;
            }
        }
        Ok(())
    }
    pub async fn trim(&self) -> Result<()> {
        let now = (self.clock)();
        let before = (now - self.retention_seconds()?).max(now - DEFAULT_KEEP);
        for table in ["pulse_values", "pulse_entries"] {
            self.connection
                .table(table)
                .r#where("timestamp", "<=", before)
                .delete()
                .await?;
        }
        let periods = self
            .connection
            .table("pulse_aggregates")
            .distinct()
            .pluck_values("period")
            .await?;
        for period in periods {
            if let Some(p) = number(&period) {
                self.connection
                    .table("pulse_aggregates")
                    .r#where("period", "=", period)
                    .r#where("bucket", "<=", (now - p as i64 * 60).max(before))
                    .delete()
                    .await?;
            }
        }
        Ok(())
    }
    fn values_query(&self, r#type: &str) -> Builder<'static> {
        self.connection
            .table("pulse_values")
            .select(["timestamp", "key", "value"])
            .r#where("type", "=", r#type)
    }
    pub async fn values(
        &self,
        r#type: &str,
        keys: Option<&[String]>,
    ) -> Result<Vec<openrust::database::Row>> {
        let mut q = self.values_query(r#type);
        if let Some(keys) = keys.filter(|k| !k.is_empty()) {
            q = q.where_in("key", keys.iter().cloned().map(Sql::Text).collect());
        }
        Ok(q.get_rows().await?)
    }
    pub async fn values_bytes(
        &self,
        r#type: &str,
        keys: Option<&[Vec<u8>]>,
    ) -> Result<Vec<openrust::database::Row>> {
        let mut query = self.values_query(r#type);
        if let Some(keys) = keys.filter(|keys| !keys.is_empty()) {
            let bindings: Vec<_> = keys.iter().map(|key| Self::value_key(key)).collect();
            let binary_placeholder = match self.connection.get_driver_name() {
                "sqlite" => "cast(? as text)",
                "pgsql" => "convert_from(?, 'UTF8')",
                _ => "?",
            };
            let placeholders = bindings
                .iter()
                .map(|key| match key {
                    Sql::Bytes(_) => binary_placeholder,
                    _ => "?",
                })
                .collect::<Vec<_>>()
                .join(", ");
            query = query.where_raw(
                &format!("{} in ({placeholders})", self.wrap("key")),
                bindings,
            );
        }
        Ok(query.get_rows().await?)
    }
}
impl super::Storage for DatabaseStorage {
    fn values<'a>(
        &'a self,
        r#type: &'a str,
        keys: Option<&'a [String]>,
    ) -> crate::PulseFuture<'a, Vec<openrust::database::Row>> {
        Box::pin(self.values(r#type, keys))
    }
    fn values_bytes<'a>(
        &'a self,
        r#type: &'a str,
        keys: Option<&'a [Vec<u8>]>,
    ) -> crate::PulseFuture<'a, Vec<openrust::database::Row>> {
        Box::pin(self.values_bytes(r#type, keys))
    }
    fn graph<'a>(
        &'a self,
        types: &'a [String],
        aggregate: &'a str,
        interval: i64,
    ) -> crate::PulseFuture<'a, super::Graph> {
        Box::pin(self.graph(types, aggregate, interval))
    }
    fn graph_bytes<'a>(
        &'a self,
        types: &'a [String],
        aggregate: &'a str,
        interval: i64,
    ) -> crate::PulseFuture<'a, super::ByteGraph> {
        Box::pin(self.graph_bytes(types, aggregate, interval))
    }
    fn aggregate<'a>(
        &'a self,
        r#type: &'a str,
        aggregates: &'a [String],
        interval: i64,
        order_by: Option<&'a str>,
        direction: &'a str,
        limit: u64,
    ) -> crate::PulseFuture<'a, Vec<openrust::database::Row>> {
        Box::pin(self.aggregate(r#type, aggregates, interval, order_by, direction, limit))
    }
    fn aggregate_types<'a>(
        &'a self,
        types: &'a [String],
        aggregate: &'a str,
        interval: i64,
        order_by: Option<&'a str>,
        direction: &'a str,
        limit: u64,
    ) -> crate::PulseFuture<'a, Vec<openrust::database::Row>> {
        Box::pin(self.aggregate_types(types, aggregate, interval, order_by, direction, limit))
    }
    fn aggregate_total<'a>(
        &'a self,
        types: &'a [String],
        aggregate: &'a str,
        interval: i64,
    ) -> crate::PulseFuture<'a, indexmap::IndexMap<String, Option<f64>>> {
        Box::pin(self.aggregate_total(types, aggregate, interval))
    }

    fn store<'a>(&'a self, items: &'a [Item]) -> crate::PulseFuture<'a, ()> {
        Box::pin(self.store(items))
    }
    fn store_batch<'a>(
        &'a self,
        id: &'a str,
        expires_at: i64,
        items: &'a [Item],
    ) -> crate::PulseFuture<'a, ()> {
        Box::pin(self.store_items(items, Some((Arc::from(id), expires_at))))
    }
    fn purge<'a>(&'a self, types: Option<&'a [String]>) -> crate::PulseFuture<'a, ()> {
        Box::pin(self.purge(types))
    }
    fn trim(&self) -> crate::PulseFuture<'_, ()> {
        Box::pin(self.trim())
    }
}
pub(super) fn number(v: &Sql) -> Option<f64> {
    match v {
        Sql::Integer(v) => Some(*v as f64),
        Sql::Unsigned(v) => Some(*v as f64),
        Sql::Real(v) => Some(*v),
        Sql::Text(v) => v.parse().ok(),
        _ => None,
    }
}
