use super::DatabaseStorage;
use super::database_storage::number;
use crate::{Error, Result};
use indexmap::IndexMap;
use openrust::database::{Row, Value as Sql, query::Builder};
use std::collections::BTreeMap;

type GraphSeries = IndexMap<String, IndexMap<String, Option<f64>>>;
pub type Graph = BTreeMap<String, GraphSeries>;
pub type ByteGraph = BTreeMap<Vec<u8>, GraphSeries>;
fn validate(aggregate: &str) -> Result<()> {
    if ["count", "min", "max", "sum", "avg"].contains(&aggregate) {
        Ok(())
    } else {
        Err(Error::InvalidAggregate(aggregate.into()))
    }
}
impl DatabaseStorage {
    fn interval(&self, interval: i64) -> Result<(i64, i64, i64)> {
        if interval < 60 || interval % 60 != 0 {
            return Err(Error::InvalidConfiguration(
                "interval must contain whole positive minutes".into(),
            ));
        }
        let now = (self.clock)();
        let period = interval / 60;
        let oldest = now.div_euclid(period) * period - interval + period;
        Ok((period, now - interval + 1, oldest))
    }
    fn aggregate_sql(&self, aggregate: &str, column: &str) -> String {
        format!(
            "{}({})",
            if aggregate == "count" {
                "sum"
            } else {
                aggregate
            },
            self.wrap(column)
        )
    }
    pub async fn graph(&self, types: &[String], aggregate: &str, interval: i64) -> Result<Graph> {
        self.graph_with_keys(types, aggregate, interval, |row| text(row, "key"))
            .await
    }

    /// 按原始键读取图表序列，保留字节不同的分组。
    pub async fn graph_bytes(
        &self,
        types: &[String],
        aggregate: &str,
        interval: i64,
    ) -> Result<ByteGraph> {
        self.graph_with_keys(types, aggregate, interval, |row| match row.get("key") {
            Some(Sql::Text(value)) => Ok(value.as_bytes().to_vec()),
            Some(Sql::Bytes(value)) => Ok(value.clone()),
            _ => Err(Error::StateUnavailable),
        })
        .await
    }

    async fn graph_with_keys<K: Ord>(
        &self,
        types: &[String],
        aggregate: &str,
        interval: i64,
        key: impl Fn(&Row) -> Result<K>,
    ) -> Result<BTreeMap<K, GraphSeries>> {
        validate(aggregate)?;
        let (period, _, _) = self.interval(interval)?;
        let now = (self.clock)();
        let first = now.div_euclid(period) * period - 59 * period;
        let rows = self
            .connection
            .table("pulse_aggregates")
            .select(["bucket", "type", "key", "value"])
            .where_in("type", types.iter().cloned().map(Sql::Text).collect())
            .r#where("aggregate", "=", aggregate)
            .r#where("period", "=", period)
            .r#where("bucket", ">=", first)
            .order_by_column("bucket", "asc")
            .get_rows()
            .await?;
        let mut padding = IndexMap::new();
        for i in 0..60 {
            padding.insert(bucket_label(first + i * period)?, None);
        }
        let structure: IndexMap<_, _> =
            types.iter().map(|t| (t.clone(), padding.clone())).collect();
        let mut graph = BTreeMap::new();
        for row in rows {
            let key = key(&row)?;
            let r#type = text(&row, "type")?;
            let bucket = row
                .get("bucket")
                .and_then(number)
                .ok_or(Error::StateUnavailable)? as i64;
            graph
                .entry(key)
                .or_insert_with(|| structure.clone())
                .entry(r#type)
                .or_insert_with(|| padding.clone())
                .insert(bucket_label(bucket)?, row.get("value").and_then(number));
        }
        Ok(graph)
    }
    fn map_keys(
        &self,
        mut query: Builder<'static>,
        columns: &[String],
    ) -> Result<Builder<'static>> {
        let keys = self
            .connection
            .table("pulse_entries as keys")
            .select(["key"])
            .where_column("keys.key_hash", "=", "aggregated.key_hash")
            .limit(1);
        Ok(self
            .connection
            .table("pulse_entries")
            .select(columns.iter().map(String::as_str))
            .add_select([keys.alias("key")])
            .from_sub(&mut query, "aggregated")?)
    }
    pub async fn aggregate(
        &self,
        r#type: &str,
        aggregates: &[String],
        interval: i64,
        order_by: Option<&str>,
        direction: &str,
        limit: u64,
    ) -> Result<Vec<Row>> {
        if aggregates.is_empty() {
            return Ok(Vec::new());
        }
        for a in aggregates {
            validate(a)?;
        }
        let order = order_by.unwrap_or(&aggregates[0]);
        if !aggregates.iter().any(|a| a == order) {
            return Err(Error::InvalidAggregate(order.into()));
        }
        let (period, window, oldest) = self.interval(interval)?;
        let mut tail = self.connection.table("pulse_entries").select(["key_hash"]);
        for a in aggregates {
            let expression = if a == "count" {
                "count(*)".into()
            } else {
                format!("{a}({})", self.wrap("value"))
            };
            tail = tail.select_raw(&format!("{expression} as {}", self.wrap(a)), vec![]);
        }
        tail = tail
            .r#where("type", "=", r#type)
            .r#where("timestamp", ">=", window)
            .r#where("timestamp", "<=", oldest - 1)
            .group_by(["key_hash"]);
        for current in aggregates {
            let mut buckets = self
                .connection
                .table("pulse_aggregates")
                .select(["key_hash"]);
            for a in aggregates {
                let expression = if a == current {
                    self.aggregate_sql(a, "value")
                } else {
                    "null".into()
                };
                buckets = buckets.select_raw(&format!("{expression} as {}", self.wrap(a)), vec![]);
            }
            buckets = buckets
                .r#where("period", "=", period)
                .r#where("type", "=", r#type)
                .r#where("aggregate", "=", current.as_str())
                .r#where("bucket", ">=", oldest)
                .group_by(["key_hash"]);
            tail = tail.union_all(&mut buckets)?;
        }
        let mut grouped = self
            .connection
            .table("pulse_entries")
            .select(["key_hash"])
            .from_sub(&mut tail, "results")?;
        for a in aggregates {
            grouped = grouped.select_raw(
                &format!("{} as {}", self.aggregate_sql(a, a), self.wrap(a)),
                vec![],
            );
        }
        grouped = grouped
            .group_by(["key_hash"])
            .order_by_column(order, direction)
            .limit(limit);
        Ok(self.map_keys(grouped, aggregates)?.get_rows().await?)
    }
    pub async fn aggregate_types(
        &self,
        types: &[String],
        aggregate: &str,
        interval: i64,
        order_by: Option<&str>,
        direction: &str,
        limit: u64,
    ) -> Result<Vec<Row>> {
        validate(aggregate)?;
        if types.is_empty() {
            return Ok(vec![]);
        }
        let order = order_by.unwrap_or(&types[0]);
        if !types.iter().any(|t| t == order) {
            return Err(Error::InvalidConfiguration(
                "orderBy must be a requested type".into(),
            ));
        }
        let (period, window, oldest) = self.interval(interval)?;
        let mut tail = self.connection.table("pulse_entries").select(["key_hash"]);
        let mut buckets = self
            .connection
            .table("pulse_aggregates")
            .select(["key_hash"]);
        for t in types {
            let conditional = format!(
                "case when ({} = ?) then {} else null end",
                self.wrap("type"),
                if aggregate == "count" {
                    "true".into()
                } else {
                    self.wrap("value")
                }
            );
            tail = tail.select_raw(
                &format!("{aggregate}({conditional}) as {}", self.wrap(t)),
                vec![t.clone().into()],
            );
            let conditional = format!(
                "case when ({} = ?) then {} else null end",
                self.wrap("type"),
                self.wrap("value")
            );
            buckets = buckets.select_raw(
                &format!(
                    "{}({conditional}) as {}",
                    if aggregate == "count" {
                        "sum"
                    } else {
                        aggregate
                    },
                    self.wrap(t)
                ),
                vec![t.clone().into()],
            );
        }
        tail = tail
            .where_in("type", types.iter().cloned().map(Sql::Text).collect())
            .r#where("timestamp", ">=", window)
            .r#where("timestamp", "<=", oldest - 1)
            .group_by(["key_hash"]);
        buckets = buckets
            .r#where("period", "=", period)
            .where_in("type", types.iter().cloned().map(Sql::Text).collect())
            .r#where("aggregate", "=", aggregate)
            .r#where("bucket", ">=", oldest)
            .group_by(["key_hash"]);
        tail = tail.union_all(&mut buckets)?;
        let mut grouped = self
            .connection
            .table("pulse_entries")
            .select(["key_hash"])
            .from_sub(&mut tail, "results")?;
        for t in types {
            grouped = grouped.select_raw(
                &format!("{} as {}", self.aggregate_sql(aggregate, t), self.wrap(t)),
                vec![],
            );
        }
        grouped = grouped
            .group_by(["key_hash"])
            .order_by_column(order, direction)
            .limit(limit);
        Ok(self.map_keys(grouped, types)?.get_rows().await?)
    }
    pub async fn aggregate_total(
        &self,
        types: &[String],
        aggregate: &str,
        interval: i64,
    ) -> Result<IndexMap<String, Option<f64>>> {
        validate(aggregate)?;
        let (period, window, oldest) = self.interval(interval)?;
        let tail_sql = if aggregate == "count" {
            "count(*)".into()
        } else {
            format!("{aggregate}({})", self.wrap("value"))
        };
        let mut tail = self
            .connection
            .table("pulse_entries")
            .select(["type"])
            .select_raw(&format!("{tail_sql} as {}", self.wrap(aggregate)), vec![])
            .where_in("type", types.iter().cloned().map(Sql::Text).collect())
            .r#where("timestamp", ">=", window)
            .r#where("timestamp", "<=", oldest - 1)
            .group_by(["type"]);
        let mut buckets = self
            .connection
            .table("pulse_aggregates")
            .select(["type"])
            .select_raw(
                &format!(
                    "{} as {}",
                    self.aggregate_sql(aggregate, "value"),
                    self.wrap(aggregate)
                ),
                vec![],
            )
            .r#where("period", "=", period)
            .where_in("type", types.iter().cloned().map(Sql::Text).collect())
            .r#where("aggregate", "=", aggregate)
            .r#where("bucket", ">=", oldest)
            .group_by(["type"]);
        tail = tail.union_all(&mut buckets)?;
        let rows = self
            .connection
            .table("pulse_entries")
            .select(["type"])
            .select_raw(
                &format!(
                    "{} as {}",
                    self.aggregate_sql(aggregate, aggregate),
                    self.wrap(aggregate)
                ),
                vec![],
            )
            .from_sub(&mut tail, "child")?
            .group_by(["type"])
            .get_rows()
            .await?;
        rows.into_iter()
            .map(|r| Ok((text(&r, "type")?, r.get(aggregate).and_then(number))))
            .collect()
    }
}
fn text(row: &Row, column: &str) -> Result<String> {
    match row.get(column) {
        Some(Sql::Text(v)) => Ok(v.clone()),
        _ => Err(Error::StateUnavailable),
    }
}
fn bucket_label(timestamp: i64) -> Result<String> {
    Ok(jiff::Timestamp::from_second(timestamp)
        .map_err(|_| Error::StateUnavailable)?
        .to_zoned(jiff::tz::TimeZone::UTC)
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string())
}
