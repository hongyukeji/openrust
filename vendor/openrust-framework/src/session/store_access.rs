use std::{sync::Arc, time::Duration};

use tokio::sync::Mutex;

use crate::{contracts::session::SessionHandler, database::Value};

use super::{SessionResult, Write};

pub(super) type SessionMatcher = Arc<dyn Fn(&[u8]) -> bool + Send + Sync>;

#[derive(Clone)]
pub(super) enum Change {
    Write {
        id: String,
        payload: Arc<[u8]>,
        mode: Write,
    },
    Destroy(String),
    PruneOther {
        user_id: Value,
        except: String,
        matches: SessionMatcher,
    },
    CollectGarbage(Duration),
}

/// 并行的下游分支共用会话驱动，并单独暂存各自的写入与撤销。
pub(super) struct StoreAccess {
    driver: Arc<Mutex<Box<dyn SessionHandler>>>,
    pending: Option<Vec<Change>>,
}

impl StoreAccess {
    pub(super) fn new(driver: Box<dyn SessionHandler>) -> Self {
        Self {
            driver: Arc::new(Mutex::new(driver)),
            pending: None,
        }
    }

    pub(super) fn fork(&self) -> Self {
        Self {
            driver: self.driver.clone(),
            pending: Some(self.pending.clone().unwrap_or_default()),
        }
    }

    pub(super) fn is_fork(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn stage(&mut self) {
        self.pending.get_or_insert_with(Vec::new);
    }

    pub(super) async fn accept(&mut self) -> SessionResult<()> {
        if let Some(changes) = self.pending.take() {
            let mut driver = self.driver.lock().await;
            for change in changes {
                apply(driver.as_mut(), change).await?;
            }
        }
        Ok(())
    }

    pub(super) async fn change(&mut self, change: Change) -> SessionResult<()> {
        if let Some(changes) = &mut self.pending {
            changes.push(change);
            return Ok(());
        }
        apply(self.driver.lock().await.as_mut(), change).await
    }

    pub(super) async fn read(&mut self, id: &str) -> SessionResult<Option<Vec<u8>>> {
        if let Some(changes) = &self.pending {
            for change in changes.iter().rev() {
                match change {
                    Change::Write {
                        id: target,
                        payload,
                        ..
                    } if target == id => return Ok(Some(payload.to_vec())),
                    Change::Destroy(target) if target == id => return Ok(None),
                    _ => {}
                }
            }
        }
        self.driver.lock().await.read(id).await
    }

    pub(super) async fn gc(&mut self, lifetime: Duration) -> SessionResult<Option<u64>> {
        self.driver.lock().await.gc(lifetime).await
    }
}

async fn apply(driver: &mut dyn SessionHandler, change: Change) -> SessionResult<()> {
    match change {
        Change::Write { id, payload, mode } => driver.write_with_mode(&id, &payload, mode).await,
        Change::Destroy(id) => driver.destroy(&id).await,
        Change::PruneOther {
            user_id,
            except,
            matches,
        } => {
            if let Err(error) = driver
                .destroy_other_sessions(&user_id, &except, matches.as_ref())
                .await
            {
                // 指纹已经失效，存储清理失败时仍保留当前设备已保存的新会话。
                let _ = crate::log::Log::log_exception(
                    crate::log::Level::Warning,
                    "清理旧认证会话失败",
                    &error,
                    &Default::default(),
                );
            }
            Ok(())
        }
        Change::CollectGarbage(lifetime) => {
            if let Err(error) = driver.gc(lifetime).await {
                let _ = crate::log::Log::log_exception(
                    crate::log::Level::Warning,
                    "自动清理过期会话失败",
                    &error,
                    &Default::default(),
                );
            }
            Ok(())
        }
    }
}
