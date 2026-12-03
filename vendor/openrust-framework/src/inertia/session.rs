use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use ::inertia::session::{Session, key};
use serde_json::Value;

use crate::{contracts::session::Session as _, http::HttpError, session::Store};

const KEYS: [&str; 4] = [
    key::FLASH,
    key::ERRORS,
    key::CLEAR_HISTORY,
    key::PRESERVE_FRAGMENT,
];

/// Inertia 的异步协议只读写自己的请求级会话键。修改在 Web 会话保存前合回。
#[derive(Clone)]
pub(super) struct Bridge(Arc<Mutex<Changes>>);

struct Changes {
    values: BTreeMap<String, Value>,
    dirty: BTreeSet<String>,
}

impl Bridge {
    pub(super) fn capture(session: &Store) -> Self {
        Self(Arc::new(Mutex::new(Changes {
            values: KEYS
                .into_iter()
                .filter_map(|key| {
                    session
                        .get(key)
                        .map(|value| (key.to_owned(), value.clone()))
                })
                .collect(),
            dirty: BTreeSet::new(),
        })))
    }

    pub(super) fn apply(self, session: &mut Store) -> Result<(), HttpError> {
        let mut changes = self.0.lock().expect("Inertia 会话锁中毒");
        for key in std::mem::take(&mut changes.dirty) {
            if let Some(value) = changes.values.remove(&key) {
                session
                    .put(&key, value)
                    .map_err(|source| HttpError::Internal {
                        source: Box::new(source),
                    })?;
            } else {
                session.forget(&[&key]);
            }
        }
        Ok(())
    }
}

impl Session for Bridge {
    async fn get(&self, key: &str) -> Option<Value> {
        self.0
            .lock()
            .expect("Inertia 会话锁中毒")
            .values
            .get(key)
            .cloned()
    }

    async fn put(&self, key: &str, value: Value) {
        let mut changes = self.0.lock().expect("Inertia 会话锁中毒");
        changes.values.insert(key.to_owned(), value);
        changes.dirty.insert(key.to_owned());
    }

    async fn pull(&self, key: &str) -> Option<Value> {
        let mut changes = self.0.lock().expect("Inertia 会话锁中毒");
        let value = changes.values.remove(key)?;
        changes.dirty.insert(key.to_owned());
        Some(value)
    }

    async fn forget(&self, key: &str) {
        let _ = self.pull(key).await;
    }
}
