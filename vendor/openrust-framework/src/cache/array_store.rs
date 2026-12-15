use std::{num::NonZeroU64, sync::Arc, time::Duration};

use super::{
    CacheFuture, CacheResult, TaggedCache, Value,
    engine::{self, Engine, Record},
    store::StoreCore,
};

/// Stores values and locks in application memory.
pub struct ArrayStore(StoreCore);

super::store::impl_store!(
    ArrayStore,
    fn replace_pair<'a>(
        &'a self,
        entries: &'a [(String, Value); 2],
        expected: [&'a Value; 2],
        ttl: Option<NonZeroU64>,
    ) -> CacheFuture<'a, CacheResult<Option<bool>>> {
        Box::pin(async move {
            let Engine::Array(items) = &self.0.data else {
                return Ok(None);
            };
            let mut items = items
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = engine::now()?;
            for ((key, _), old) in entries.iter().zip(expected) {
                if !items
                    .get(key)
                    .is_some_and(|item| item.expires > now && &item.value == old)
                {
                    return Ok(Some(false));
                }
            }
            if let Some(ttl) = ttl {
                let expires = engine::expires(Some(Duration::from_millis(ttl.get())))?;
                for (key, value) in entries {
                    items.insert(
                        key.clone(),
                        Record {
                            value: value.clone(),
                            expires,
                        },
                    );
                }
            } else {
                for (key, _) in entries {
                    items.remove(key);
                }
            }
            Ok(Some(true))
        })
    },
    fn tags(self: Arc<Self>, names: &[&str]) -> CacheResult<TaggedCache> {
        Ok(TaggedCache::new(self, names))
    },
    fn supports_tags(&self) -> bool {
        true
    }
);

impl ArrayStore {
    pub fn new() -> Self {
        Self(StoreCore::new(
            Engine::array(),
            Engine::array(),
            String::new(),
            false,
            true,
        ))
    }
}

impl Default for ArrayStore {
    fn default() -> Self {
        Self::new()
    }
}
