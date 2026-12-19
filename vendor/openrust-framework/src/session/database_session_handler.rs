use std::{
    sync::{Arc, OnceLock},
    time::{Duration, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::{
    contracts::session::SessionHandler,
    database::{
        Connection, Row, Value,
        query::{Builder, Record},
    },
};

use super::{SessionError, SessionFuture, SessionResult, Write};

const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
const MAX_ENCODED_BYTES: usize = MAX_PAYLOAD_BYTES.div_ceil(3) * 4;

/// Request metadata persisted with a database session. A missing field leaves its column untouched.
#[derive(Clone, Default)]
pub struct DatabaseSessionMetadata {
    pub user_id: Option<Value>,
    pub ip_address: Option<Option<String>>,
    pub user_agent: Option<String>,
}

/// 数据库会话候选的已有元数据；归属仍须核对Guard登录值及安全指纹。
/// 不自动序列化，避免把原始会话ID当作公开设备标识返回客户端。
#[derive(Clone, Debug)]
pub struct DatabaseSessionRecord {
    pub id: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub last_activity: i64,
}

/// Stores sessions in the configured database table on the write connection.
pub struct DatabaseSessionHandler {
    connection: Connection,
    table: String,
    lifetime: Duration,
    metadata: DatabaseSessionMetadata,
    request_user: Option<Arc<OnceLock<Value>>>,
}

impl DatabaseSessionHandler {
    pub fn new(
        connection: Connection,
        table: impl Into<String>,
        minutes: u64,
    ) -> SessionResult<Self> {
        let table = table.into();
        if table.trim().is_empty() {
            return Err(SessionError::Configuration);
        }
        let seconds = minutes
            .checked_mul(60)
            .filter(|seconds| i64::try_from(*seconds).is_ok())
            .ok_or(SessionError::Configuration)?;
        Ok(Self {
            connection: connection.without_modification_tracking(),
            table,
            lifetime: Duration::from_secs(seconds),
            metadata: DatabaseSessionMetadata::default(),
            request_user: None,
        })
    }

    pub fn set_metadata(&mut self, metadata: DatabaseSessionMetadata) -> &mut Self {
        self.metadata = metadata;
        self
    }

    pub(super) fn track_request_user(&mut self) -> Arc<OnceLock<Value>> {
        self.request_user.get_or_insert_with(Arc::default).clone()
    }

    /// Checks row existence, including expired rows that have not been collected.
    pub async fn validate_id(&self, id: &str) -> SessionResult<bool> {
        self.by_id(id)
            .select(["id"])
            .first_row()
            .await
            .map(|row| row.is_some())
            .map_err(|_| SessionError::Storage)
    }

    /// 只按索引读取未过期候选，不将user_id列当作完整认证归属证明。
    pub async fn sessions_for(&self, user_id: Value) -> SessionResult<Vec<DatabaseSessionRecord>> {
        let rows = self
            .query()
            .select(["id", "ip_address", "user_agent", "last_activity"])
            .r#where("user_id", "=", user_id)
            .r#where("last_activity", ">=", cutoff(self.lifetime)?)
            .order_by_desc("last_activity")
            .order_by_column("id", "asc")
            .get_rows()
            .await
            .map_err(|_| SessionError::Storage)?;
        rows.into_iter()
            .map(|row| {
                let text = |key: &str| -> SessionResult<Option<String>> {
                    match row.get(key) {
                        Some(Value::Text(value)) => Ok(Some(value.clone())),
                        Some(Value::Null) | None => Ok(None),
                        _ => Err(SessionError::Encoding),
                    }
                };
                let last_activity = match row.get("last_activity") {
                    Some(Value::Integer(value)) => *value,
                    Some(Value::Unsigned(value)) => {
                        i64::try_from(*value).map_err(|_| SessionError::Encoding)?
                    }
                    _ => return Err(SessionError::Encoding),
                };
                Ok(DatabaseSessionRecord {
                    id: text("id")?.ok_or(SessionError::Encoding)?,
                    ip_address: text("ip_address")?,
                    user_agent: text("user_agent")?,
                    last_activity,
                })
            })
            .collect()
    }

    fn query(&self) -> Builder<'static> {
        self.connection.table(&self.table).use_write_pdo()
    }

    fn by_id(&self, id: &str) -> Builder<'static> {
        // 保留主键索引查找，再排除排序规则忽略的大小写及尾空格差异。
        self.query()
            .r#where("id", "=", id)
            .where_exact_text("id", id)
    }

    pub(super) async fn destroy_snapshot(
        &self,
        id: &str,
        user_id: Value,
        payload: &[u8],
    ) -> SessionResult<bool> {
        self.by_id(id)
            .r#where("user_id", "=", user_id)
            .r#where("last_activity", ">=", cutoff(self.lifetime)?)
            .where_exact_text("payload", &STANDARD.encode(payload))
            .delete()
            .await
            .map(|count| count == 1)
            .map_err(|_| SessionError::Storage)
    }

    fn record(&self, id: &str, payload: &[u8]) -> SessionResult<Record> {
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(SessionError::PayloadTooLarge);
        }
        let mut row = Record::from([
            ("id".into(), id.into()),
            ("last_activity".into(), now()?.into()),
            ("payload".into(), STANDARD.encode(payload).into()),
        ]);
        if let Some(user_id) = self
            .request_user
            .as_deref()
            .and_then(OnceLock::get)
            .or(self.metadata.user_id.as_ref())
        {
            row.insert("user_id".into(), user_id.clone());
        }
        if let Some(ip) = &self.metadata.ip_address {
            row.insert(
                "ip_address".into(),
                ip.as_deref().map_or(Value::Null, Value::from),
            );
        }
        if let Some(agent) = &self.metadata.user_agent {
            row.insert(
                "user_agent".into(),
                agent.chars().take(500).collect::<String>().into(),
            );
        }
        Ok(row)
    }
}

fn encoded_payload(row: &Row) -> SessionResult<&[u8]> {
    match row.get("payload") {
        Some(Value::Text(value)) => Ok(value.as_bytes()),
        Some(Value::Bytes(value)) => Ok(value.as_slice()),
        _ => Err(SessionError::Encoding),
    }
}

fn decode_payload(payload: &[u8]) -> SessionResult<Vec<u8>> {
    if payload.len() > MAX_ENCODED_BYTES {
        return Err(SessionError::PayloadTooLarge);
    }
    let decoded = STANDARD
        .decode(payload)
        .map_err(|_| SessionError::Encoding)?;
    if decoded.len() > MAX_PAYLOAD_BYTES {
        return Err(SessionError::PayloadTooLarge);
    }
    Ok(decoded)
}

impl SessionHandler for DatabaseSessionHandler {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            let row = self
                .by_id(id)
                .select(["payload", "last_activity"])
                .first_row()
                .await
                .map_err(|_| SessionError::Storage)?;
            let Some(row) = row else { return Ok(None) };
            let activity = match row.get("last_activity") {
                Some(Value::Integer(value)) => *value,
                Some(Value::Unsigned(value)) => {
                    i64::try_from(*value).map_err(|_| SessionError::Storage)?
                }
                _ => return Err(SessionError::Storage),
            };
            if activity < cutoff(self.lifetime)? {
                return Ok(None);
            }
            Ok(Some(decode_payload(encoded_payload(&row)?)?))
        })
    }

    fn write<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
    ) -> SessionFuture<'a, SessionResult<()>> {
        self.write_with_mode(id, payload, Write::New)
    }

    fn write_with_mode<'a>(
        &'a mut self,
        id: &'a str,
        payload: &'a [u8],
        mode: Write,
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            let mut row = self.record(id, payload)?;
            if mode == Write::New {
                // 普通 upsert 可能把排序规则等价的另一个会话覆盖。仅精确匹配时才允许更新。
                let rows = std::slice::from_ref(&row);
                let inserted = if self.connection.get_driver_name() == "pgsql" {
                    // PostgreSQL 事务不能在唯一冲突报错后继续执行。
                    self.query()
                        .insert_or_ignore(rows)
                        .await
                        .map_err(|_| SessionError::Storage)?
                        != 0
                } else {
                    match self.query().insert(rows).await {
                        Ok(_) => true,
                        Err(error) if error.is_unique_violation() => false,
                        Err(_) => return Err(SessionError::Storage),
                    }
                };
                if inserted {
                    return Ok(());
                }
            }
            row.remove("id");
            let changed = self
                .by_id(id)
                .update(row)
                .await
                .map_err(|_| SessionError::Storage)?;
            if mode == Write::New && changed == 0 && !self.validate_id(id).await? {
                return Err(SessionError::Storage);
            }
            Ok(())
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.by_id(id)
                .delete()
                .await
                .map(|_| ())
                .map_err(|_| SessionError::Storage)
        })
    }

    fn destroy_other_sessions<'a>(
        &'a mut self,
        user_id: &'a Value,
        except: &'a str,
        matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            let handler = &*self;
            // 原值必须按字节比较，避免数据库的文本排序规则将不同正文视为相同。
            let unchanged = match handler.connection.get_driver_name() {
                "mysql" | "mariadb" => "CAST(payload AS BINARY) = CAST(? AS BINARY)",
                "pgsql" => "convert_to(payload, 'UTF8') = convert_to(?, 'UTF8')",
                "sqlsrv" => "CAST(payload AS VARBINARY(MAX)) = CAST(? AS VARBINARY(MAX))",
                _ => "CAST(payload AS BLOB) = CAST(? AS BLOB)",
            };
            handler
                .query()
                .select(["id", "payload"])
                .r#where("user_id", "=", user_id.clone())
                .r#where("id", "!=", except)
                .chunk_by_id_with(
                    32,
                    |rows, _| async move {
                        for row in rows {
                            let Ok(encoded) = encoded_payload(&row) else {
                                continue;
                            };
                            let Ok(payload) = decode_payload(encoded) else {
                                continue;
                            };
                            if !matches(&payload) {
                                continue;
                            }
                            let (Some(Value::Text(id)), Ok(encoded)) =
                                (row.get("id"), std::str::from_utf8(encoded))
                            else {
                                continue;
                            };
                            handler
                                .by_id(id)
                                .r#where("user_id", "=", user_id.clone())
                                .where_raw(unchanged, vec![Value::from(encoded)])
                                .delete()
                                .await?;
                        }
                        Ok(true)
                    },
                    Some("id"),
                    None,
                )
                .await
                .map(|_| ())
                .map_err(|_| SessionError::Storage)
        })
    }

    fn gc(&mut self, max_lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async move {
            self.query()
                .r#where("last_activity", "<", cutoff(max_lifetime)?)
                .delete()
                .await
                .map(Some)
                .map_err(|_| SessionError::Storage)
        })
    }
}

fn cutoff(lifetime: Duration) -> SessionResult<i64> {
    let lifetime = i64::try_from(lifetime.as_secs()).map_err(|_| SessionError::Configuration)?;
    Ok(now()?.saturating_sub(lifetime))
}

fn now() -> SessionResult<i64> {
    let seconds = crate::time::as_system_time(crate::time::clock_timestamp())
        .duration_since(UNIX_EPOCH)
        .map_err(|_| SessionError::Clock)?
        .as_secs();
    i64::try_from(seconds).map_err(|_| SessionError::Clock)
}
