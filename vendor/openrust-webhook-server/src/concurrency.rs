use std::time::{Duration, SystemTime, UNIX_EPOCH};

use openrust::{
    cache::{Cache, Repository, limiters::ConcurrencyLease},
    support::facades::Config,
};

use crate::{DeliveryConcurrencyLimits, Error, Result, delivery_store::hash};

impl DeliveryConcurrencyLimits {
    pub(crate) async fn acquire(
        self,
        scope_key: &str,
        endpoint: Option<&str>,
        timeout: u32,
    ) -> Result<Vec<ConcurrencyLease>> {
        let per_endpoint = endpoint.zip(self.sends_per_endpoint);
        let mut leases = Vec::new();
        if self.sends_per_scope.is_none() && per_endpoint.is_none() {
            return Ok(leases);
        }
        let selected = Config::get(CACHE_FIELD).map_err(|_| Error::InvalidConfig(CACHE_FIELD))?;
        let store_name = match selected {
            Some(value) if !value.is_null() => value,
            _ => Config::get("cache.default")
                .map_err(|_| Error::InvalidConfig(CACHE_FIELD))?
                .ok_or(Error::InvalidConfig(CACHE_FIELD))?,
        };
        let store_name = store_name
            .as_str()
            .filter(|name| !name.is_empty())
            .ok_or(Error::InvalidConfig(CACHE_FIELD))?;
        if Config::get(&format!("cache.stores.{store_name}.driver"))
            .map_err(|_| Error::InvalidConfig(CACHE_FIELD))?
            .as_ref()
            .and_then(|driver| driver.as_str())
            .is_some_and(|driver| matches!(driver, "null" | "failover"))
        {
            return Err(Error::InvalidConfig(CACHE_FIELD));
        }
        let store =
            Cache::store(Some(store_name)).map_err(|_| Error::InvalidConfig(CACHE_FIELD))?;
        let lease_seconds = u64::from(timeout) + 5;
        let slots = self
            .sends_per_scope
            .map(|limit| (format!("webhook:send:{scope_key}:scope:"), limit))
            .into_iter()
            .chain(per_endpoint.map(|(id, limit)| {
                (
                    format!("webhook:send:{scope_key}:endpoint:{}:", hash(id.as_bytes())),
                    limit,
                )
            }));
        for (key, limit) in slots {
            match acquire_slot(&store, key, limit.get() as usize, lease_seconds).await {
                Ok(slot) => leases.push(slot),
                Err(error) => {
                    release_slots(leases).await;
                    return Err(error);
                }
            }
        }
        Ok(leases)
    }
}

const CACHE_FIELD: &str = "webhook-server.concurrency_cache";

async fn acquire_slot(
    store: &Repository,
    key: String,
    limit: usize,
    lease_seconds: u64,
) -> Result<ConcurrencyLease> {
    let slot = store
        .funnel(key)
        .map_err(|_| Error::InvalidConfig(CACHE_FIELD))?
        .limit(limit)
        .release_after(lease_seconds)
        .block(0)
        .acquire()
        .await
        .map_err(|_| Error::InvalidConfig(CACHE_FIELD))?;
    slot.ok_or_else(|| Error::RateLimited {
        retry_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs() as i64
            + 1,
    })
}

pub(crate) async fn release_slots(leases: Vec<ConcurrencyLease>) {
    for lease in leases {
        let _ = lease.release().await;
    }
}
