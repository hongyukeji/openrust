use std::{num::NonZeroU64, sync::Arc, time::Duration};

use crate::{
    cache::{CacheError, Ttl, Value},
    contracts::{cache::Repository, session::SessionHandler},
};

use super::{SessionError, SessionFuture, SessionResult, Write, store::MAX_PAYLOAD_BYTES};

/// Stores sessions using a configured cache store.
#[derive(Clone)]
pub struct CacheBasedSessionHandler {
    cache: Arc<dyn Repository>,
    lifetime: Duration,
}

impl CacheBasedSessionHandler {
    pub fn new(cache: Arc<dyn Repository>, lifetime: Duration) -> Self {
        Self { cache, lifetime }
    }

    /// Returns the cache repository used for session payloads.
    pub fn get_cache(&self) -> Arc<dyn Repository> {
        self.cache.clone()
    }
}

impl SessionHandler for CacheBasedSessionHandler {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            match self
                .cache
                .get(id)
                .await
                .map_err(|_| SessionError::Storage)?
            {
                None => Ok(None),
                Some(Value::Bytes(bytes)) if bytes.len() <= MAX_PAYLOAD_BYTES => Ok(Some(bytes)),
                Some(Value::Bytes(_)) => Err(SessionError::PayloadTooLarge),
                Some(_) => Err(SessionError::Encoding),
            }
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
            if payload.len() > MAX_PAYLOAD_BYTES {
                return Err(SessionError::PayloadTooLarge);
            }
            if self.lifetime.is_zero() {
                return self.destroy(id).await;
            }
            let seconds =
                i64::try_from(self.lifetime.as_secs()).map_err(|_| SessionError::Configuration)?;
            let value = Value::Bytes(payload.to_vec());
            if mode == Write::Existing
                && let Some(ttl) = NonZeroU64::new(self.lifetime.as_secs())
            {
                match self.cache.put_if_present(id, &value, ttl).await {
                    Ok(_) => return Ok(()),
                    Err(CacheError::AtomicUpdateUnsupported) => {}
                    Err(_) => return Err(SessionError::Storage),
                }
            }
            let stored = self
                .cache
                .put(id, &value, Some(Ttl::Seconds(seconds)))
                .await
                .map_err(|_| SessionError::Storage)?;
            if stored {
                Ok(())
            } else {
                Err(SessionError::Storage)
            }
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.cache
                .forget(id)
                .await
                .map_err(|_| SessionError::Storage)?;
            Ok(())
        })
    }

    fn gc(&mut self, _: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async { Ok(Some(0)) })
    }
}
