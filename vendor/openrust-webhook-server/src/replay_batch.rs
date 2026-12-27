use std::collections::HashSet;

use crate::{DeliveryService, Error, Result, delivery_store::check_id, replay::check_replay_audit};

pub(crate) const MAX_REPLAY_BATCH_SIZE: usize = 100;

#[derive(Clone, Copy, Debug, Default)]
pub enum ReplayBatchMode {
    #[default]
    Failed,
    IncludeSucceeded,
    Restore,
}

#[derive(Debug, serde::Serialize)]
pub struct ReplayBatchReport {
    pub registered: usize,
    pub results: Vec<ReplayBatchResult>,
}

#[derive(Debug, serde::Serialize)]
pub struct ReplayBatchResult {
    pub original_delivery_id: String,
    #[serde(flatten)]
    pub outcome: ReplayBatchOutcome,
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ReplayBatchOutcome {
    Registered {
        delivery_id: String,
        generation: u32,
    },
    Denied,
    Unavailable,
    Conflict,
    RateLimited {
        retry_at: i64,
    },
    Failed,
}

impl DeliveryService {
    /// 依传入顺序分别授权并登记显式选定的投递，单项失败保留已登记的回执。
    pub async fn replay_batch(
        &self,
        ids: &[&str],
        actor: &str,
        reason: &str,
        mode: ReplayBatchMode,
    ) -> Result<ReplayBatchReport> {
        check_replay_audit(actor, reason)?;
        if !(1..=MAX_REPLAY_BATCH_SIZE).contains(&ids.len()) {
            return Err(Error::InvalidConfig("replay.batch_size"));
        }
        let mut unique = HashSet::with_capacity(ids.len());
        for id in ids {
            if check_id(id).is_err() || !unique.insert(*id) {
                return Err(Error::InvalidConfig("replay.batch_ids"));
            }
        }

        let mut registered = 0;
        let mut results = Vec::with_capacity(ids.len());
        for &id in ids {
            let attempt = match mode {
                ReplayBatchMode::Failed => self.replay(id, actor, reason, false).await,
                ReplayBatchMode::IncludeSucceeded => self.replay(id, actor, reason, true).await,
                ReplayBatchMode::Restore => self.restore(id, actor, reason).await,
            };
            let outcome = match attempt {
                Ok(receipt) => {
                    registered += 1;
                    ReplayBatchOutcome::Registered {
                        delivery_id: receipt.delivery_id,
                        generation: receipt.generation,
                    }
                }
                Err(Error::ReplayDenied | Error::TargetDenied) => ReplayBatchOutcome::Denied,
                Err(Error::ReplayUnavailable | Error::EndpointPaused | Error::EndpointRevoked) => {
                    ReplayBatchOutcome::Unavailable
                }
                Err(Error::ReplayConflict) => ReplayBatchOutcome::Conflict,
                Err(Error::RateLimited { retry_at }) => {
                    ReplayBatchOutcome::RateLimited { retry_at }
                }
                Err(_) => ReplayBatchOutcome::Failed,
            };
            results.push(ReplayBatchResult {
                original_delivery_id: id.to_owned(),
                outcome,
            });
        }
        Ok(ReplayBatchReport {
            registered,
            results,
        })
    }
}
