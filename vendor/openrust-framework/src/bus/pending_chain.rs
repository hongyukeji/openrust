use std::collections::{HashSet, VecDeque};

use crate::{
    database::Transaction,
    queue::{
        Delay, DispatchOptions, DispatchResult, Payload, QueueError, QueueFuture, QueueResult,
    },
    support::facades::Queue,
};

use super::{ChainedBatch, PendingBatch};

/// An application callback invoked when a chain member fails permanently.
pub type ChainCallback =
    for<'a> fn(&'a Payload, &'a QueueError) -> QueueFuture<'a, QueueResult<()>>;

/// A boolean or a lazy test for conditional chain dispatch.
pub trait ChainCondition {
    fn evaluate(self) -> bool;
}

impl ChainCondition for bool {
    fn evaluate(self) -> bool {
        self
    }
}

impl<F: FnOnce() -> bool> ChainCondition for F {
    fn evaluate(self) -> bool {
        self()
    }
}

/// Dispatches jobs in sequence, with each success making the next job available.
pub struct PendingChain {
    jobs: VecDeque<Payload>,
    options: DispatchOptions,
    catches: Vec<String>,
}

impl PendingChain {
    pub(super) fn new(jobs: impl IntoIterator<Item = Payload>) -> Self {
        Self {
            jobs: jobs.into_iter().collect(),
            options: DispatchOptions::default(),
            catches: Vec::new(),
        }
    }

    pub fn on_connection(mut self, name: impl Into<String>) -> Self {
        self.options.connection = Some(name.into());
        self
    }

    pub fn on_queue(mut self, name: impl Into<String>) -> Self {
        self.options.queue = Some(name.into());
        self
    }

    /// 设置链上各任务可覆盖的默认连接。
    pub fn all_on_connection(self, name: impl Into<String>) -> Self {
        self.on_connection(name)
    }

    /// 设置链上各任务可覆盖的默认队列。
    pub fn all_on_queue(self, name: impl Into<String>) -> Self {
        self.on_queue(name)
    }

    /// Delays the first job in the chain.
    pub fn delay(mut self, delay: impl Into<Delay>) -> Self {
        self.options.delay = Some(delay.into());
        self
    }

    /// 将链构建器指定的首任务延迟设为零。
    pub fn without_delay(self) -> Self {
        self.delay(std::time::Duration::ZERO)
    }

    pub fn after_commit(mut self) -> Self {
        self.options = self.options.after_commit();
        self
    }

    pub fn before_commit(mut self) -> Self {
        self.options = self.options.before_commit();
        self
    }

    pub fn prepend(mut self, job: Payload) -> Self {
        self.jobs.push_front(job);
        self
    }

    pub fn append(mut self, job: Payload) -> Self {
        self.jobs.push_back(job);
        self
    }

    /// Adds a batch as one step, waiting for its terminal state before continuing.
    pub fn append_batch(self, batch: PendingBatch) -> QueueResult<Self> {
        Ok(self.append(ChainedBatch::payload(batch)?))
    }

    pub fn prepend_batch(self, batch: PendingBatch) -> QueueResult<Self> {
        Ok(self.prepend(ChainedBatch::payload(batch)?))
    }

    pub fn catch(mut self, callback: impl Into<String>) -> Self {
        self.catches.push(callback.into());
        self
    }

    /// Dispatches the chain if the condition passes.
    pub async fn dispatch_if(
        self,
        condition: impl ChainCondition,
    ) -> QueueResult<Option<DispatchResult>> {
        if condition.evaluate() {
            return self.dispatch().await.map(Some);
        }
        Ok(None)
    }

    /// Dispatches the chain if the condition does not pass.
    pub async fn dispatch_unless(
        self,
        condition: impl ChainCondition,
    ) -> QueueResult<Option<DispatchResult>> {
        self.dispatch_if(!condition.evaluate()).await
    }

    pub async fn dispatch(self) -> QueueResult<DispatchResult> {
        self.dispatch_with_transaction(None).await
    }

    pub async fn dispatch_in_transaction(
        self,
        transaction: &mut Transaction,
    ) -> QueueResult<DispatchResult> {
        self.dispatch_with_transaction(Some(transaction)).await
    }

    async fn dispatch_with_transaction(
        mut self,
        transaction: Option<&mut Transaction>,
    ) -> QueueResult<DispatchResult> {
        let mut ids = HashSet::with_capacity(self.jobs.len());
        if self
            .jobs
            .iter()
            .any(|job| !job.is_unattached() || !ids.insert(job.uuid()))
        {
            return Err(QueueError::InvalidPayload);
        }
        let queue = Queue::manager()?;
        queue.validate_chain_routes(&self.jobs, &self.options)?;
        queue.validate_chained_batches(&self.jobs, &self.options)?;
        let head = self.jobs.pop_front().ok_or(QueueError::InvalidPayload)?;
        for name in &self.catches {
            queue.chain_callback(name)?;
        }
        let head = head.with_chain_route(&self.options).with_chain(
            self.jobs,
            self.catches
                .into_iter()
                .map(crate::queue::ChainCatchEntry::Named)
                .collect(),
        );
        let options = head.first_chain_options(self.options);
        queue.dispatch(head, options, transaction).await
    }
}
