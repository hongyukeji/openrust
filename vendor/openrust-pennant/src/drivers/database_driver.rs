use crate::{
    Driver, Error, FeatureFuture, FeatureScopes, FeatureValue, FeatureValues, Resolver, Result,
    Scope,
};
use openrust::database::{
    Connection, Row, Value as Sql,
    query::{Builder, Record},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct DatabaseDriver {
    connection: Connection,
    table: String,
    timezone: openrust::support::DateTimezone,
    pub(crate) resolvers: crate::contracts::Definitions,
    pub(crate) use_morph_map: Arc<AtomicBool>,
    pub(crate) events: Option<Arc<openrust::events::Dispatcher>>,
}
impl DatabaseDriver {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            table: "features".into(),
            timezone: openrust::support::DateTimezone::UTC,
            resolvers: Arc::default(),
            use_morph_map: Arc::new(AtomicBool::new(false)),
            events: None,
        }
    }
    pub fn with_table(mut self, table: impl Into<String>) -> Result<Self> {
        let table = table.into();
        if table.is_empty() {
            return Err(Error::InvalidConfiguration);
        }
        self.table = table;
        Ok(self)
    }
    pub fn with_timezone(mut self, timezone: &str) -> Result<Self> {
        self.timezone =
            openrust::support::Date::timezone(timezone).map_err(|_| Error::InvalidConfiguration)?;
        Ok(self)
    }
    fn feature_row(&self, feature: &str, scope: &Scope) -> Builder<'static> {
        self.connection
            .table(&self.table)
            .r#where("name", "=", feature)
            .r#where(
                "scope",
                "=",
                scope.serialize(self.use_morph_map.load(Ordering::Relaxed)),
            )
    }
    async fn retrieve(
        &self,
        feature: &str,
        scope: &Scope,
        after_conflict: bool,
    ) -> Result<Option<Row>> {
        let query = self.feature_row(feature, scope);
        let query = if after_conflict {
            query.use_write_pdo().shared_lock()
        } else {
            query
        };
        Ok(query.first_row().await?)
    }
    async fn insert_missing(&self, rows: &[Record]) -> Result<bool> {
        if rows.is_empty() {
            return Ok(true);
        }
        let table = self.connection.table(&self.table);
        if self.connection.get_driver_name() == "pgsql" {
            // PostgreSQL 的唯一键错误会终止当前事务。
            return Ok(table.insert_or_ignore(rows).await? == rows.len() as u64);
        }
        match table.insert(rows).await {
            Ok(_) => Ok(true),
            Err(source) if source.is_unique_violation() => Ok(false),
            Err(source) => Err(source.into()),
        }
    }
    // 返回抢先写入的原始记录，由各入口按自己的值契约解码。
    async fn insert_or_read_winner(
        &self,
        feature: &str,
        scope: &Scope,
        value: &Value,
    ) -> Result<Option<Row>> {
        let row = record(
            feature,
            scope,
            value,
            self.use_morph_map.load(Ordering::Relaxed),
            &self.timezone,
        )?;
        for _ in 0..3 {
            if self.insert_missing(std::slice::from_ref(&row)).await? {
                return Ok(None);
            }
            if let Some(winner) = self.retrieve(feature, scope, true).await? {
                return Ok(Some(winner));
            }
        }
        Err(Error::InvalidValue)
    }
    fn resolver(&self, feature: &str) -> Result<Option<Resolver>> {
        Ok(self
            .resolvers
            .read()
            .map_err(|_| Error::StateUnavailable)?
            .get(feature)
            .cloned())
    }
}
impl Driver for DatabaseDriver {
    fn supports_set_all(&self) -> bool {
        true
    }
    fn define(&self, feature: &str, resolver: Resolver) -> Result<()> {
        self.resolvers
            .write()
            .map_err(|_| Error::StateUnavailable)?
            .insert(feature.into(), resolver);
        Ok(())
    }
    fn defined(&self) -> Result<Vec<String>> {
        Ok(self
            .resolvers
            .read()
            .map_err(|_| Error::StateUnavailable)?
            .keys()
            .cloned()
            .collect())
    }
    fn stored(&self) -> FeatureFuture<'_, Vec<String>> {
        Box::pin(async move {
            self.connection
                .table(&self.table)
                .distinct()
                .pluck_values("name")
                .await?
                .into_iter()
                .map(|value| match value {
                    Sql::Text(value) => Ok(value),
                    _ => Err(Error::InvalidValue),
                })
                .collect()
        })
    }
    fn get<'a>(&'a self, feature: &'a str, scope: &'a Scope) -> FeatureFuture<'a, Value> {
        Box::pin(async move {
            if let Some(row) = self.retrieve(feature, scope, false).await? {
                return decode(&row);
            }
            let Some(resolver) = self.resolver(feature)? else {
                crate::events::dispatch(
                    self.events.as_ref(),
                    crate::events::UnknownFeatureResolved {
                        feature: feature.into(),
                        scope: scope.clone(),
                    },
                )
                .await?;
                return Ok(Value::Bool(false));
            };
            let value = resolver(scope.clone()).await?;
            match self.insert_or_read_winner(feature, scope, &value).await? {
                Some(row) => decode(&row),
                None => Ok(value),
            }
        })
    }
    fn typed_values<'a>(
        &'a self,
        features: &'a [&'a str],
        scopes: &'a [Scope],
    ) -> FeatureFuture<'a, openrust::feature::__StoredValues> {
        Box::pin(async move {
            if features.is_empty() || scopes.is_empty() {
                return Ok(BTreeMap::new());
            }
            let morph_map = self.use_morph_map.load(Ordering::Relaxed);
            let rows = self
                .connection
                .table(&self.table)
                .where_in(
                    "name",
                    features
                        .iter()
                        .map(|name| Sql::Text((*name).into()))
                        .collect(),
                )
                .where_in(
                    "scope",
                    scopes
                        .iter()
                        .map(|scope| Sql::Text(scope.serialize(morph_map)))
                        .collect(),
                )
                .get_rows()
                .await?;
            rows.into_iter()
                .map(
                    |row| match (row.get("name"), row.get("scope"), row.get("value")) {
                        (Some(Sql::Text(name)), Some(Sql::Text(scope)), Some(Sql::Text(value))) => {
                            Ok(((name.clone(), scope.clone()), value.clone()))
                        }
                        _ => Err(Error::InvalidValue),
                    },
                )
                .collect()
        })
    }
    fn save_resolved<'a>(
        &'a self,
        feature: &'a str,
        scope: &'a Scope,
        valid: fn(&Value) -> bool,
        value: Value,
        replace: bool,
    ) -> FeatureFuture<'a, Value> {
        Box::pin(async move {
            let new_row = record(
                feature,
                scope,
                &value,
                self.use_morph_map.load(Ordering::Relaxed),
                &self.timezone,
            )?;
            for attempt in 0..3 {
                let current = if replace || attempt > 0 {
                    self.feature_row(feature, scope)
                        .use_write_pdo()
                        .lock_for_update()
                        .first_row()
                        .await?
                } else {
                    None
                };
                let Some(row) = current else {
                    if self.insert_missing(std::slice::from_ref(&new_row)).await? {
                        return Ok(value);
                    }
                    continue;
                };
                let Some(Sql::Text(previous)) = row.get("value") else {
                    return Err(Error::InvalidValue);
                };
                if let Ok(winner) = serde_json::from_str(previous)
                    && valid(&winner)
                {
                    return Ok(winner);
                }
                // 只修复刚检查过的原始值，避免覆盖另一请求已写入的有效值。
                let updated = self
                    .feature_row(feature, scope)
                    .where_exact_text("value", previous)
                    .update(Record::from([
                        ("value".into(), new_row["value"].clone()),
                        ("updated_at".into(), new_row["updated_at"].clone()),
                    ]))
                    .await?;
                if updated > 0 {
                    tracing::warn!(feature, "特性存储值无法解码，已重新解析");
                    return Ok(value);
                }
            }
            Err(Error::InvalidValue)
        })
    }
    fn get_all<'a>(&'a self, features: &'a FeatureScopes) -> FeatureFuture<'a, FeatureValues> {
        Box::pin(async move {
            if features.values().all(Vec::is_empty) {
                return Ok(features.keys().map(|name| (name.clone(), vec![])).collect());
            }
            for retry in 0..=2 {
                let mut query = self.connection.table(&self.table);
                if retry > 0 {
                    query = query.use_write_pdo().shared_lock();
                }
                for (feature, scopes) in features {
                    for scope in scopes {
                        query = query.or_where_nested(|query| {
                            query.r#where("name", "=", feature.as_str()).r#where(
                                "scope",
                                "=",
                                scope.serialize(self.use_morph_map.load(Ordering::Relaxed)),
                            )
                        });
                    }
                }
                let rows = query.get_rows().await?;
                let mut records = BTreeMap::new();
                for row in rows {
                    let text = |name| match row.get(name) {
                        Some(Sql::Text(value)) => Ok(value.clone()),
                        _ => Err(Error::InvalidValue),
                    };
                    records.insert((text("name")?, text("scope")?), decode(&row)?);
                }
                let mut results = FeatureValues::new();
                let mut inserts = Vec::new();
                for (feature, scopes) in features {
                    let resolver = self.resolver(feature)?;
                    let mut values = Vec::new();
                    for scope in scopes {
                        let key = (
                            feature.clone(),
                            scope.serialize(self.use_morph_map.load(Ordering::Relaxed)),
                        );
                        let value = if let Some(value) = records.get(&key) {
                            value.clone()
                        } else if let Some(resolver) = &resolver {
                            let value = resolver(scope.clone()).await?;
                            // Duplicate requested scopes share the first resolved insert.
                            records.insert(key, value.clone());
                            inserts.push(record(
                                feature,
                                scope,
                                &value,
                                self.use_morph_map.load(Ordering::Relaxed),
                                &self.timezone,
                            )?);
                            value
                        } else {
                            crate::events::dispatch(
                                self.events.as_ref(),
                                crate::events::UnknownFeatureResolved {
                                    feature: feature.into(),
                                    scope: scope.clone(),
                                },
                            )
                            .await?;
                            Value::Bool(false)
                        };
                        values.push(value);
                    }
                    results.insert(feature.clone(), values);
                }
                if self.insert_missing(&inserts).await? {
                    return Ok(results);
                }
            }
            Err(Error::InvalidValue)
        })
    }
    fn set<'a>(
        &'a self,
        feature: &'a str,
        scope: &'a Scope,
        value: Value,
    ) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            self.connection
                .table(&self.table)
                .upsert(
                    &[record(
                        feature,
                        scope,
                        &value,
                        self.use_morph_map.load(Ordering::Relaxed),
                        &self.timezone,
                    )?],
                    &["name", "scope"],
                    Some(&["value", "updated_at"]),
                )
                .await?;
            Ok(())
        })
    }
    fn set_all<'a>(&'a self, features: &'a [FeatureValue]) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            let rows = features
                .iter()
                .map(|feature| {
                    record(
                        &feature.feature,
                        &feature.scope,
                        &feature.value,
                        self.use_morph_map.load(Ordering::Relaxed),
                        &self.timezone,
                    )
                })
                .collect::<Result<Vec<_>>>()?;
            self.connection
                .table(&self.table)
                .upsert(&rows, &["name", "scope"], Some(&["value", "updated_at"]))
                .await?;
            Ok(())
        })
    }
    fn set_for_all_scopes<'a>(&'a self, feature: &'a str, value: Value) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            self.connection
                .table(&self.table)
                .r#where("name", "=", feature)
                .update(BTreeMap::from([
                    ("value".into(), Sql::Text(value.to_string())),
                    ("updated_at".into(), timestamp(&self.timezone)?),
                ]))
                .await?;
            Ok(())
        })
    }
    fn delete<'a>(&'a self, feature: &'a str, scope: &'a Scope) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            self.connection
                .table(&self.table)
                .r#where("name", "=", feature)
                .r#where(
                    "scope",
                    "=",
                    scope.serialize(self.use_morph_map.load(Ordering::Relaxed)),
                )
                .delete()
                .await?;
            Ok(())
        })
    }
    fn purge<'a>(&'a self, features: Option<&'a [String]>) -> FeatureFuture<'a, ()> {
        Box::pin(async move {
            let query = self.connection.table(&self.table);
            match features {
                None => {
                    query.delete().await?;
                }
                Some(features) => {
                    query
                        .where_in("name", features.iter().cloned().map(Sql::Text).collect())
                        .delete()
                        .await?;
                }
            }
            Ok(())
        })
    }
}
fn record(
    feature: &str,
    scope: &Scope,
    value: &Value,
    use_morph_map: bool,
    timezone: &openrust::support::DateTimezone,
) -> Result<Record> {
    let now = timestamp(timezone)?;
    Ok(BTreeMap::from([
        ("name".into(), feature.into()),
        ("scope".into(), scope.serialize(use_morph_map).into()),
        ("value".into(), value.to_string().into()),
        ("created_at".into(), now.clone()),
        ("updated_at".into(), now),
    ]))
}
fn timestamp(timezone: &openrust::support::DateTimezone) -> Result<Sql> {
    Ok(openrust::support::Date::now(Some(timezone.clone()))
        .map_err(|_| Error::InvalidValue)?
        .as_date_time()
        .strftime("%Y-%m-%d %H:%M:%S")
        .to_string()
        .into())
}
fn decode(row: &Row) -> Result<Value> {
    match row.get("value") {
        Some(Sql::Text(value)) => serde_json::from_str(value).map_err(|_| Error::InvalidValue),
        _ => Err(Error::InvalidValue),
    }
}
