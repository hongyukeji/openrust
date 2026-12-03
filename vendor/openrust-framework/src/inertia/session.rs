use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use ::inertia::{
    ValidationErrors,
    session::{Session, key},
};
use indexmap::IndexMap;
use serde_json::Value;

use crate::{
    contracts::session::Session as _, http::HttpError, session::Store, support::ViewErrorBag,
};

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
    validation: Option<ViewErrorBag>,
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
            validation: session
                .get("errors")
                .cloned()
                .and_then(|value| serde_json::from_value(value).ok()),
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
        let value = changes.values.remove(key);
        if value.is_some() {
            changes.dirty.insert(key.to_owned());
        }
        if key == key::ERRORS
            && let Some(validation) = changes.validation.take()
        {
            // 原有 Web 错误包由 Session 闪存老化管理，不覆盖请求内新写入的错误。
            let mut bags: IndexMap<String, ValidationErrors> = value
                .and_then(|value| serde_json::from_value(value).ok())
                .unwrap_or_default();
            for (name, messages) in validation.get_bags() {
                let bag = bags.entry(name.clone()).or_default();
                for (field, descriptions) in messages.messages() {
                    for message in descriptions {
                        bag.add(field, message);
                    }
                }
            }
            return Some(serde_json::to_value(bags).expect("验证错误包可序列化"));
        }
        value
    }

    async fn forget(&self, key: &str) {
        let _ = self.pull(key).await;
    }
}
