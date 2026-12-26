use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use tokio::sync::OnceCell;

use crate::http::HttpError;

use super::SessionLock;

type SharedLock = Arc<OnceCell<Mutex<Option<SessionLock>>>>;

/// 保持同一 HTTP 请求的会话锁，直至选中分支的写回结束。
#[derive(Default)]
pub(crate) struct BranchSessions {
    locks: Mutex<HashMap<String, SharedLock>>,
}

tokio::task_local! {
    static CURRENT: Option<Arc<BranchSessions>>;
}

impl BranchSessions {
    pub(crate) fn current() -> Option<Arc<Self>> {
        CURRENT.try_with(Clone::clone).ok().flatten()
    }

    pub(crate) async fn scope<F: Future>(self: &Arc<Self>, future: F) -> F::Output {
        CURRENT.scope(Some(self.clone()), future).await
    }

    pub(crate) async fn request_scope<F: Future>(future: F) -> F::Output {
        CURRENT.scope(None, future).await
    }

    pub(super) async fn acquire(
        &self,
        id: &str,
        acquire: impl Future<Output = Result<Option<SessionLock>, HttpError>>,
    ) -> Result<(), HttpError> {
        let lock = self
            .locks
            .lock()
            .expect("会话分支锁表已损坏")
            .entry(id.to_owned())
            .or_default()
            .clone();
        lock.get_or_try_init(|| async { acquire.await.map(Mutex::new) })
            .await?;
        Ok(())
    }

    pub(crate) async fn release(&self) -> Result<(), HttpError> {
        let locks = std::mem::take(&mut *self.locks.lock().expect("会话分支锁表已损坏"));
        let mut result = Ok(());
        for lock in locks.into_values() {
            if let Some(lock) = Arc::into_inner(lock)
                .and_then(OnceCell::into_inner)
                .and_then(|slot| slot.into_inner().expect("会话分支锁已损坏"))
            {
                result = result.and(lock.release().await);
            }
        }
        result
    }
}
