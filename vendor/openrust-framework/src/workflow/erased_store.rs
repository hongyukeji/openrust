//! 工作流 Store 对象安全适配。
// 源自固定上游，许可证见 LICENSE-UPSTREAM.md。

use std::collections::BTreeMap;
use std::time::Duration;

use futures_util::future::BoxFuture;
use jiff::Timestamp;

use super::RunId;
use super::store::{
    Claim, Created, Delivery, Entry, Filter, Lease, NewRun, Outcome, RunRecord, Store, Waited,
};
use crate::Result;

/// 应用解析的工作流存储。
pub trait ErasedStore: Send + Sync + 'static {
    fn create(&self, run: NewRun) -> BoxFuture<'_, Result<Created>>;
    fn claim(&self, id: RunId, lease: Duration) -> BoxFuture<'_, Result<Claim>>;
    fn claim_for(
        &self,
        id: RunId,
        lease: Duration,
        scheduled_for: Option<Timestamp>,
    ) -> BoxFuture<'_, Result<Claim>> {
        Box::pin(async move {
            if let Some(deadline) = scheduled_for
                && let Some(run) = self.find(id).await?
                && !run.status.has_ended()
                && run.wake_at != Some(deadline)
            {
                return Ok(Claim::Superseded);
            }
            self.claim(id, lease).await
        })
    }
    fn record<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        entry: Entry,
    ) -> BoxFuture<'a, Result<bool>>;
    fn wait<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        token: &'a str,
        number: u32,
    ) -> BoxFuture<'a, Result<Waited>>;
    fn stop_waiting<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        token: &'a str,
    ) -> BoxFuture<'a, Result<bool>>;
    fn resume<'a>(&'a self, token: &'a str, value: String) -> BoxFuture<'a, Result<Delivery>>;
    fn waiting<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<Option<RunId>>>;
    fn set_attributes<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        attributes: BTreeMap<String, String>,
    ) -> BoxFuture<'a, Result<bool>>;
    fn renew<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        duration: Duration,
    ) -> BoxFuture<'a, Result<bool>>;
    fn release<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        outcome: Outcome,
        now: Timestamp,
    ) -> BoxFuture<'a, Result<bool>>;
    fn find(&self, id: RunId) -> BoxFuture<'_, Result<Option<RunRecord>>>;
    fn entries(&self, id: RunId) -> BoxFuture<'_, Result<Vec<Entry>>>;
    fn list(&self, filter: Filter) -> BoxFuture<'_, Result<Vec<RunRecord>>>;
    fn cancel(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
    ) -> BoxFuture<'_, Result<bool>>;
    fn cancel_matching(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
        filter: Filter,
    ) -> BoxFuture<'_, Result<bool>> {
        Box::pin(async move {
            if !self.find(id).await?.is_some_and(|run| filter.matches(&run)) {
                return Ok(false);
            }
            self.cancel(id, reason, now).await
        })
    }
    fn retry(&self, id: RunId, now: Timestamp) -> BoxFuture<'_, Result<bool>>;
    fn overdue(&self, now: Timestamp) -> BoxFuture<'_, Result<Vec<RunRecord>>>;
    fn overdue_page(
        &self,
        now: Timestamp,
        after: Option<RunId>,
        limit: usize,
    ) -> BoxFuture<'_, Result<Vec<RunRecord>>> {
        Box::pin(async move {
            Ok(super::store::recovery_page(
                self.overdue(now).await?,
                after,
                limit,
            ))
        })
    }
    fn prune(&self, before: Timestamp) -> BoxFuture<'_, Result<u64>>;
}

impl<S: Store> ErasedStore for S {
    fn create(&self, run: NewRun) -> BoxFuture<'_, Result<Created>> {
        Box::pin(Store::create(self, run))
    }

    fn claim(&self, id: RunId, lease: Duration) -> BoxFuture<'_, Result<Claim>> {
        Box::pin(Store::claim(self, id, lease))
    }

    fn claim_for(
        &self,
        id: RunId,
        lease: Duration,
        scheduled_for: Option<Timestamp>,
    ) -> BoxFuture<'_, Result<Claim>> {
        Box::pin(Store::claim_for(self, id, lease, scheduled_for))
    }

    fn record<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        entry: Entry,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::record(self, id, lease, entry))
    }

    fn wait<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        token: &'a str,
        number: u32,
    ) -> BoxFuture<'a, Result<Waited>> {
        Box::pin(Store::wait(self, id, lease, token, number))
    }

    fn stop_waiting<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        token: &'a str,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::stop_waiting(self, id, lease, token))
    }

    fn resume<'a>(&'a self, token: &'a str, value: String) -> BoxFuture<'a, Result<Delivery>> {
        Box::pin(Store::resume(self, token, value))
    }

    fn waiting<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<Option<RunId>>> {
        Box::pin(Store::waiting(self, token))
    }

    fn set_attributes<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        attributes: BTreeMap<String, String>,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::set_attributes(self, id, lease, attributes))
    }

    fn renew<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        duration: Duration,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::renew(self, id, lease, duration))
    }

    fn release<'a>(
        &'a self,
        id: RunId,
        lease: &'a Lease,
        outcome: Outcome,
        now: Timestamp,
    ) -> BoxFuture<'a, Result<bool>> {
        Box::pin(Store::release(self, id, lease, outcome, now))
    }

    fn find(&self, id: RunId) -> BoxFuture<'_, Result<Option<RunRecord>>> {
        Box::pin(Store::find(self, id))
    }

    fn entries(&self, id: RunId) -> BoxFuture<'_, Result<Vec<Entry>>> {
        Box::pin(Store::entries(self, id))
    }

    fn list(&self, filter: Filter) -> BoxFuture<'_, Result<Vec<RunRecord>>> {
        Box::pin(Store::list(self, filter))
    }

    fn cancel(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
    ) -> BoxFuture<'_, Result<bool>> {
        Box::pin(Store::cancel(self, id, reason, now))
    }

    fn cancel_matching(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
        filter: Filter,
    ) -> BoxFuture<'_, Result<bool>> {
        Box::pin(Store::cancel_matching(self, id, reason, now, filter))
    }

    fn retry(&self, id: RunId, now: Timestamp) -> BoxFuture<'_, Result<bool>> {
        Box::pin(Store::retry(self, id, now))
    }

    fn overdue(&self, now: Timestamp) -> BoxFuture<'_, Result<Vec<RunRecord>>> {
        Box::pin(Store::overdue(self, now))
    }

    fn overdue_page(
        &self,
        now: Timestamp,
        after: Option<RunId>,
        limit: usize,
    ) -> BoxFuture<'_, Result<Vec<RunRecord>>> {
        Box::pin(Store::overdue_page(self, now, after, limit))
    }

    fn prune(&self, before: Timestamp) -> BoxFuture<'_, Result<u64>> {
        Box::pin(Store::prune(self, before))
    }
}
