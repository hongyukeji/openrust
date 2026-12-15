use std::sync::{Arc, Mutex};

use crate::session::{SessionError, Store};

type ReturnSlot = Arc<Mutex<Option<Store>>>;

#[derive(Default)]
pub(super) struct SessionLease {
    store: Option<Store>,
    send_to: Option<ReturnSlot>,
    receive_from: Option<ReturnSlot>,
}

impl SessionLease {
    pub(super) fn is_lent(&self) -> bool {
        self.receive_from.is_some()
    }

    pub(super) fn as_ref(&self) -> Option<&Store> {
        self.store.as_ref()
    }

    pub(super) fn as_mut(&mut self) -> Option<&mut Store> {
        self.store.as_mut()
    }

    pub(super) fn set(&mut self, store: Store) {
        self.store = Some(store);
    }

    pub(super) fn take(&mut self) -> Option<Store> {
        self.store.take()
    }

    pub(super) fn lend(&mut self) -> Result<Self, SessionError> {
        self.reclaim()?;
        let Some(store) = self.take() else {
            return Ok(Self::default());
        };
        let slot = Arc::new(Mutex::new(None));
        self.receive_from = Some(slot.clone());
        Ok(Self {
            store: Some(store),
            send_to: Some(slot),
            receive_from: None,
        })
    }

    pub(super) fn reclaim(&mut self) -> Result<bool, SessionError> {
        let Some(slot) = &self.receive_from else {
            return Ok(false);
        };
        let store = slot.lock().expect("请求会话归还锁已损坏").take();
        self.store = Some(store.ok_or(SessionError::Configuration)?);
        self.receive_from = None;
        Ok(true)
    }
}

impl Drop for SessionLease {
    fn drop(&mut self) {
        if self.send_to.is_some() {
            let _ = self.reclaim();
            if let Some(slot) = self.send_to.take() {
                *slot.lock().expect("请求会话归还锁已损坏") = self.take();
            }
        }
    }
}
