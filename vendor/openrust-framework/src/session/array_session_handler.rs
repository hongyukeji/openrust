use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime},
};

use crate::contracts::session::SessionHandler;

use super::{Identity, SessionError, SessionFuture, SessionResult, SessionStore, Write};

struct Record {
    written: SystemTime,
    payload: Vec<u8>,
    user_id: Option<serde_json::Value>,
}

/// 应用内共享的会话存储。克隆共享记录，独立创建的实例互不影响。
#[derive(Clone, Default)]
pub struct MemoryStore {
    records: Arc<Mutex<HashMap<String, Record>>>,
}

impl std::fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryStore").finish_non_exhaustive()
    }
}

fn now() -> SystemTime {
    crate::time::as_system_time(crate::time::clock_timestamp())
}

impl MemoryStore {
    fn read_bytes(&self, id: &str, lifetime: Duration) -> SessionResult<Option<Vec<u8>>> {
        let time = now();
        let records = self.records.lock().map_err(|_| SessionError::Storage)?;
        Ok(records
            .get(id)
            .filter(|record| time.duration_since(record.written).unwrap_or_default() <= lifetime)
            .map(|record| record.payload.clone()))
    }

    fn save(
        &self,
        id: &str,
        payload: Vec<u8>,
        user_id: Option<serde_json::Value>,
        mode: Write,
    ) -> SessionResult<()> {
        if payload.len() > super::store::MAX_PAYLOAD_BYTES {
            return Err(SessionError::PayloadTooLarge);
        }
        let written = now();
        let mut records = self.records.lock().map_err(|_| SessionError::Storage)?;
        if mode == Write::New || records.contains_key(id) {
            records.insert(
                id.to_owned(),
                Record {
                    written,
                    payload,
                    user_id,
                },
            );
        }
        Ok(())
    }

    fn remove(&self, id: &str) -> SessionResult<()> {
        self.records
            .lock()
            .map_err(|_| SessionError::Storage)?
            .remove(id);
        Ok(())
    }

    fn retain(&self, keep: impl Fn(&str, &Record) -> bool) -> SessionResult<u64> {
        let mut records = self.records.lock().map_err(|_| SessionError::Storage)?;
        let previous = records.len();
        records.retain(|id, record| keep(id, record));
        Ok((previous - records.len()) as u64)
    }

    fn collect(&self, lifetime: Duration) -> SessionResult<u64> {
        let time = now();
        self.retain(|_, record| time.duration_since(record.written).unwrap_or_default() <= lifetime)
    }
}

impl SessionStore for MemoryStore {
    async fn read(&self, id: &str, lifetime: Duration) -> crate::Result<Option<String>> {
        Ok(self
            .read_bytes(id, lifetime)?
            .map(String::from_utf8)
            .transpose()?)
    }

    async fn write(
        &self,
        id: &str,
        payload: String,
        _lifetime: Duration,
        identity: &Identity,
        mode: Write,
    ) -> crate::Result<()> {
        Ok(self.save(id, payload.into_bytes(), identity.user_id().cloned(), mode)?)
    }

    async fn destroy(&self, id: &str) -> crate::Result<()> {
        Ok(self.remove(id)?)
    }

    async fn destroy_others(&self, user_id: &serde_json::Value, except: &str) -> crate::Result<()> {
        self.retain(|id, record| id == except || record.user_id.as_ref() != Some(user_id))?;
        Ok(())
    }

    async fn collect_garbage(&self, lifetime: Duration) -> crate::Result<()> {
        self.collect(lifetime)?;
        Ok(())
    }
}

/// Stores session bytes in the application's memory.
#[derive(Clone)]
pub struct ArraySessionHandler {
    store: MemoryStore,
    user: Option<Arc<OnceLock<crate::database::Value>>>,
    lifetime: Duration,
}

impl ArraySessionHandler {
    pub fn new(lifetime: Duration) -> Self {
        Self {
            store: MemoryStore::default(),
            user: None,
            lifetime,
        }
    }

    pub(super) fn track_request_user(&mut self) -> Arc<OnceLock<crate::database::Value>> {
        self.user.get_or_insert_with(Default::default).clone()
    }
}

impl SessionHandler for ArraySessionHandler {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move { self.store.read_bytes(id, self.lifetime) })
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
            let user_id = self
                .user
                .as_ref()
                .and_then(|user| user.get())
                .filter(|id| !matches!(id, crate::database::Value::Null))
                .map(super::drivers::json_id)
                .transpose()?;
            self.store.save(id, payload.to_vec(), user_id, mode)
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move { self.store.remove(id) })
    }

    fn destroy_other_sessions<'a>(
        &'a mut self,
        user_id: &'a crate::database::Value,
        except: &'a str,
        matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            if self.user.is_some() {
                let user_id = super::drivers::json_id(user_id)?;
                self.store.retain(|id, record| {
                    id == except || record.user_id.as_ref() != Some(&user_id)
                })?;
            } else {
                self.store
                    .retain(|id, record| id == except || !matches(&record.payload))?;
            }
            Ok(())
        })
    }

    fn gc(&mut self, lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async move { self.store.collect(lifetime).map(Some) })
    }
}
