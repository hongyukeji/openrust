use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use crate::database::{Connection, Row, Value as SqlValue, query::Record as SqlRecord};

use super::{
    CacheError, CacheResult, Value, backend,
    engine::{Change, Engine, FOREVER, Record, key_digest, now},
    store::StoreCore,
};

/// Stores values and locks in named database tables.
pub struct DatabaseStore(StoreCore);

super::store::impl_store!(
    DatabaseStore,
    fn replace_pair<'a>(
        &'a self,
        entries: &'a [(String, Value); 2],
        expected: [&'a Value; 2],
        ttl: Option<std::num::NonZeroU64>,
    ) -> super::CacheFuture<'a, CacheResult<Option<bool>>> {
        Box::pin(async move {
            let Engine::Database(db) = &self.0.data else {
                return Ok(None);
            };
            let mut pair = Vec::with_capacity(2);
            for ((key, value), old) in entries.iter().zip(expected) {
                pair.push((
                    key_digest(&self.0.key(key)),
                    old.clone(),
                    serde_json::to_string(value).map_err(backend)?,
                ));
            }
            pair.sort_by(|a, b| a.0.cmp(&b.0));
            db.replace_pair(pair, ttl).await.map(Some)
        })
    }
);

impl DatabaseStore {
    pub fn new(
        connection: Connection,
        table: String,
        lock_connection: Connection,
        lock_table: String,
        prefix: String,
    ) -> CacheResult<Self> {
        if !valid_table(&table) || !valid_table(&lock_table) {
            return Err(CacheError::InvalidConfiguration);
        }
        // A bare name and a schema-qualified name can refer to the same table.
        let data_name = format!(
            "{}{}",
            connection.get_table_prefix(),
            table.rsplit('.').next().unwrap_or(&table)
        );
        let lock_name = format!(
            "{}{}",
            lock_connection.get_table_prefix(),
            lock_table.rsplit('.').next().unwrap_or(&lock_table)
        );
        let separate_locks = !data_name.eq_ignore_ascii_case(&lock_name);
        let data = DatabaseBackend {
            connection,
            table,
            column: "value",
        };
        // 锁需立即对其他进程可见，不能随业务事务回滚。SQLite 只能有一个写者。
        let lock_connection = match lock_connection.get_driver_name() {
            "pgsql" | "mysql" | "mariadb" => lock_connection.outside_transaction(),
            _ => lock_connection,
        };
        let locks = DatabaseBackend {
            connection: lock_connection,
            table: lock_table,
            column: "owner",
        };
        Ok(Self(StoreCore::new(
            Engine::Database(Arc::new(data)),
            Engine::Database(Arc::new(locks)),
            prefix,
            true,
            separate_locks,
        ))
        .prune_every(Duration::from_secs(3600)))
    }

    pub fn prune_every(mut self, interval: impl Into<crate::time::ExactDuration>) -> Self {
        let interval: Duration = interval.into().into();
        self.0.pruner = match (&self.0.data, &self.0.locks) {
            (Engine::Database(data), Some(Engine::Database(locks))) if !interval.is_zero() => {
                Some(Arc::new(Pruner {
                    data: data.clone(),
                    locks: locks.clone(),
                    interval,
                    next: AtomicI64::new(0),
                }))
            }
            _ => None,
        };
        self
    }

    pub fn without_pruning(self) -> Self {
        self.prune_every(Duration::ZERO)
    }
}

pub(super) struct Pruner {
    data: Arc<DatabaseBackend>,
    locks: Arc<DatabaseBackend>,
    interval: Duration,
    next: AtomicI64,
}

impl Pruner {
    pub(super) fn schedule(self: &Arc<Self>) {
        let Ok(time) = now() else { return };
        let next = self.next.load(Ordering::Relaxed);
        if time < next || crate::support::facades::current_container().is_none() {
            return;
        }
        let delay = i64::try_from(self.interval.as_millis())
            .unwrap_or(i64::MAX)
            .max(1);
        let following = time.saturating_add(delay);
        if self
            .next
            .compare_exchange(next, following, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        let pruner = self.clone();
        if crate::task::background(async move {
            if let Err(error) = pruner.run().await {
                tracing::warn!(%error, table = %pruner.data.table, "数据库缓存自动清理失败");
            }
            Ok(())
        })
        .is_err()
        {
            let _ =
                self.next
                    .compare_exchange(following, next, Ordering::Relaxed, Ordering::Relaxed);
        }
    }

    async fn run(&self) -> CacheResult<()> {
        // 所有共享表的进程共用一个租约，清理结束后让它自然到期。
        let key = format!("cache:prune:{}", self.data.table);
        let interval = self.interval;
        let acquired = self
            .locks
            .change(&key, move |entry| {
                if entry.is_some() {
                    return Ok((Change::Keep, false));
                }
                let record = Record {
                    value: Value::from(super::owner_token().as_str()),
                    expires: super::engine::expires(Some(interval))?,
                };
                Ok((Change::Write(record), true))
            })
            .await?;
        if acquired {
            let cutoff = now()?;
            self.data.prune(cutoff).await?;
            self.locks.prune(cutoff).await?;
        }
        Ok(())
    }
}

pub(super) struct DatabaseBackend {
    connection: Connection,
    table: String,
    column: &'static str,
}

impl DatabaseBackend {
    async fn replace_pair(
        &self,
        pair: Vec<(String, Value, String)>,
        ttl: Option<std::num::NonZeroU64>,
    ) -> CacheResult<bool> {
        let pair = Arc::new(pair);
        let table: Arc<str> = self.table.as_str().into();
        let sqlite = self.connection.get_driver_name() == "sqlite";
        self.connection
            .transaction_boxed(
                move |tx| {
                    let table = table.clone();
                    let pair = pair.clone();
                    Box::pin(async move {
                        // SQLite 不支持 FOR UPDATE；先进入写事务，避免从旧快照升级。
                        if sqlite {
                            let key = pair[0].0.as_str();
                            tx.table(&table)
                                .r#where("key", "=", key)
                                .update(BTreeMap::from([("key".into(), key.into())]))
                                .await?;
                        }
                        let mut earliest = FOREVER;
                        for (key, expected, _) in pair.iter() {
                            let Some(row) = tx
                                .table(&table)
                                .r#where("key", "=", key.as_str())
                                .lock_for_update()
                                .first_row()
                                .await?
                            else {
                                return Ok(Ok(false));
                            };
                            let record = match decode(row, "value") {
                                Ok(record) => record,
                                Err(error) => return Ok(Err(error)),
                            };
                            if &record.value != expected {
                                return Ok(Ok(false));
                            }
                            earliest = earliest.min(record.expires);
                        }
                        // 等待第二把锁期间第一行也可能过期。
                        let time = match now() {
                            Ok(time) => time,
                            Err(error) => return Ok(Err(error)),
                        };
                        if earliest <= time {
                            return Ok(Ok(false));
                        }
                        let expires = match ttl {
                            Some(ms) => match i64::try_from(ms.get())
                                .ok()
                                .and_then(|ms| time.checked_add(ms))
                            {
                                Some(expiry) => Some(expiry),
                                None => return Ok(Err(CacheError::InvalidValue)),
                            },
                            None => None,
                        };
                        for (key, _, encoded) in pair.iter() {
                            let query = tx.table(&table).r#where("key", "=", key.as_str());
                            if let Some(expires) = expires {
                                query
                                    .update(BTreeMap::from([
                                        ("value".into(), encoded.as_str().into()),
                                        ("expiration".into(), expires.into()),
                                    ]))
                                    .await?;
                            } else {
                                query.delete().await?;
                            }
                        }
                        Ok(Ok(true))
                    })
                },
                3,
            )
            .await?
    }

    pub(super) async fn read(&self, key: &str) -> CacheResult<Option<Record>> {
        let key = key_digest(key);
        let row = self
            .connection
            .table(&self.table)
            .use_write_pdo()
            .r#where("key", "=", key.as_str())
            .first_row()
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let time = now()?;
        if expiration(&row).ok_or(CacheError::InvalidValue)? <= time {
            self.connection
                .table(&self.table)
                .r#where("key", "=", key)
                .r#where("expiration", "<=", time)
                .delete()
                .await?;
            return Ok(None);
        }
        decode(row, self.column).map(Some)
    }

    pub(super) async fn change<T: Send + 'static>(
        &self,
        key: &str,
        edit: impl Fn(Option<Record>) -> CacheResult<(Change, T)> + Send + Sync + 'static,
    ) -> CacheResult<T> {
        let key: Arc<str> = key_digest(key).into();
        let table: Arc<str> = self.table.as_str().into();
        let column = self.column;
        let edit = Arc::new(edit);
        self.connection
            .transaction_boxed(
                move |tx| {
                    let (key, table, edit) =
                        (Arc::clone(&key), Arc::clone(&table), Arc::clone(&edit));
                    Box::pin(async move {
                        // The no-op conflict update locks the unique row, including competing insertions.
                        tx.table(&table)
                            .upsert(
                                &[row(&key, column, String::new(), 0)],
                                &["key"],
                                Some(&["key"]),
                            )
                            .await?;
                        let current = tx
                            .table(&table)
                            .r#where("key", "=", key.as_ref())
                            .lock_for_update()
                            .first_row()
                            .await?;
                        let result = (|| {
                            let time = now()?;
                            let current = current
                                .filter(|row| expiration(row).is_some_and(|expiry| expiry > time));
                            let present = current.is_some();
                            let current = current.map(|row| decode(row, column)).transpose()?;
                            let (change, value) = edit(current)?;
                            let change = match change {
                                Change::Keep if !present => SqlChange::Remove,
                                Change::Keep => SqlChange::Keep,
                                Change::Remove => SqlChange::Remove,
                                Change::Write(entry) => SqlChange::Write(
                                    encode(&entry, column)?,
                                    database_expiration(entry.expires)?,
                                ),
                            };
                            Ok((change, value))
                        })();
                        match result {
                            Ok((SqlChange::Keep, result)) => Ok(Ok(result)),
                            Ok((SqlChange::Remove, result)) => {
                                tx.table(&table)
                                    .r#where("key", "=", key.as_ref())
                                    .delete()
                                    .await?;
                                Ok(Ok(result))
                            }
                            Ok((SqlChange::Write(value, expiration), result)) => {
                                tx.table(&table)
                                    .r#where("key", "=", key.as_ref())
                                    .update(BTreeMap::from([
                                        (column.into(), value.into()),
                                        ("expiration".into(), expiration.into()),
                                    ]))
                                    .await?;
                                Ok(Ok(result))
                            }
                            Err(error) => {
                                tx.table(&table)
                                    .r#where("key", "=", key.as_ref())
                                    .r#where("expiration", "=", 0i64)
                                    .delete()
                                    .await?;
                                Ok(Err(error))
                            }
                        }
                    })
                },
                3,
            )
            .await?
    }

    pub(super) async fn prune(&self, cutoff: i64) -> CacheResult<()> {
        const BATCH: u64 = 1000;
        loop {
            let mut expired = self.connection.table(&self.table).use_write_pdo().r#where(
                "expiration",
                "<=",
                cutoff,
            );
            let keys = expired
                .clone_query()
                .limit(BATCH)
                .pluck::<String>("key")
                .await?;
            let count = keys.len();
            if count > 0 {
                // 读取键后可能已发生续租，删除时再次检查过期条件。
                expired
                    .where_in("key", keys.into_iter().map(SqlValue::from).collect())
                    .delete()
                    .await?;
            }
            if count < BATCH as usize {
                return Ok(());
            }
        }
    }

    pub(super) async fn flush(&self) -> CacheResult<()> {
        self.connection.table(&self.table).delete().await?;
        Ok(())
    }
}

enum SqlChange {
    Keep,
    Remove,
    Write(String, i64),
}

fn row(key: &str, column: &str, value: String, expiration: i64) -> SqlRecord {
    BTreeMap::from([
        ("key".into(), key.into()),
        (column.into(), value.into()),
        ("expiration".into(), expiration.into()),
    ])
}

fn expiration(row: &Row) -> Option<i64> {
    match row.get("expiration") {
        Some(SqlValue::Integer(value)) => Some(*value),
        Some(SqlValue::Unsigned(value)) => i64::try_from(*value).ok(),
        _ => None,
    }
}

// 缓存值与锁共用 Unix 毫秒；永久缓存保留十年上限。
fn database_expiration(expires: i64) -> CacheResult<i64> {
    if expires == FOREVER {
        now()?
            .checked_add(315_360_000_000)
            .ok_or(CacheError::InvalidValue)
    } else {
        Ok(expires)
    }
}

fn encode(entry: &Record, column: &str) -> CacheResult<String> {
    if column == "owner" {
        return entry
            .value
            .as_str()
            .map(str::to_owned)
            .ok_or(CacheError::InvalidOwner);
    }
    serde_json::to_string(&entry.value).map_err(backend)
}

fn decode(row: Row, column: &str) -> CacheResult<Record> {
    let expires = expiration(&row).ok_or(CacheError::InvalidValue)?;
    let Some(SqlValue::Text(value)) = row.get(column) else {
        return Err(CacheError::InvalidValue);
    };
    let value = if column == "owner" {
        Value::from(value.as_str())
    } else {
        serde_json::from_str(value).map_err(backend)?
    };
    Ok(Record { value, expires })
}

fn valid_table(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}
