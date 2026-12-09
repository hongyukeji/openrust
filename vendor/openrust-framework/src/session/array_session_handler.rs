use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::contracts::session::SessionHandler;

use super::{SessionError, SessionFuture, SessionResult, Write};

type Records = Arc<Mutex<HashMap<String, (Instant, Vec<u8>)>>>;

/// Stores session bytes in the application's memory.
#[derive(Clone)]
pub struct ArraySessionHandler {
    records: Records,
    lifetime: Duration,
}

impl ArraySessionHandler {
    pub fn new(lifetime: Duration) -> Self {
        Self {
            records: Records::default(),
            lifetime,
        }
    }
}

impl SessionHandler for ArraySessionHandler {
    fn read<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<Option<Vec<u8>>>> {
        Box::pin(async move {
            let records = self.records.lock().map_err(|_| SessionError::Storage)?;
            Ok(records
                .get(id)
                .filter(|(written, _)| written.elapsed() <= self.lifetime)
                .map(|(_, payload)| payload.clone()))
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
            if payload.len() > super::store::MAX_PAYLOAD_BYTES {
                return Err(SessionError::PayloadTooLarge);
            }
            let mut records = self.records.lock().map_err(|_| SessionError::Storage)?;
            if mode == Write::Existing && !records.contains_key(id) {
                return Ok(());
            }
            records.insert(id.to_owned(), (Instant::now(), payload.to_vec()));
            Ok(())
        })
    }

    fn destroy<'a>(&'a mut self, id: &'a str) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.records
                .lock()
                .map_err(|_| SessionError::Storage)?
                .remove(id);
            Ok(())
        })
    }

    fn destroy_other_sessions<'a>(
        &'a mut self,
        _user_id: &'a crate::database::Value,
        except: &'a str,
        matches: &'a (dyn Fn(&[u8]) -> bool + Send + Sync),
    ) -> SessionFuture<'a, SessionResult<()>> {
        Box::pin(async move {
            self.records
                .lock()
                .map_err(|_| SessionError::Storage)?
                .retain(|id, (_, payload)| id == except || !matches(payload));
            Ok(())
        })
    }

    fn gc(&mut self, lifetime: Duration) -> SessionFuture<'_, SessionResult<Option<u64>>> {
        Box::pin(async move {
            let mut records = self.records.lock().map_err(|_| SessionError::Storage)?;
            let previous = records.len();
            records.retain(|_, (written, _)| written.elapsed() < lifetime);
            Ok(Some((previous - records.len()) as u64))
        })
    }
}
