//! 类型化任务链，沿用任务载荷及 Worker 的持久化链机制。

use std::{collections::VecDeque, future::IntoFuture};

use futures_util::future::BoxFuture;

use super::{DispatchOptions, Job, JobId, Payload, QueueError, QueueFacade, typed_job};
use crate::{Result, time::Moment};

/// 可按顺序执行的任务输入，包括单个任务、任务元组和同类型任务的迭代器。
pub trait IntoJobs<Kind = ()>: sealed::Sealed<Kind> {
    #[doc(hidden)]
    fn into_jobs(self) -> Result<Vec<Payload>>;
}

mod sealed {
    pub trait Sealed<Kind> {}
}

impl<J: Job> sealed::Sealed<()> for J {}
impl<J: Job> IntoJobs for J {
    fn into_jobs(self) -> Result<Vec<Payload>> {
        Ok(vec![typed_job::encode_job(&self)?])
    }
}

impl sealed::Sealed<()> for super::PendingBatch {}
impl IntoJobs for super::PendingBatch {
    fn into_jobs(self) -> Result<Vec<Payload>> {
        Ok(vec![self.into_chain_payload()?])
    }
}

#[doc(hidden)]
pub enum Iterable {}

impl<I: IntoIterator<Item: Job>> sealed::Sealed<Iterable> for I {}
impl<I: IntoIterator<Item: Job>> IntoJobs<Iterable> for I {
    fn into_jobs(self) -> Result<Vec<Payload>> {
        self.into_iter()
            .map(|job| typed_job::encode_job(&job))
            .collect()
    }
}

macro_rules! tuple_jobs {
    ($($name:ident),+) => {
        impl<$($name: Job),+> sealed::Sealed<()> for ($($name,)+) {}
        impl<$($name: Job),+> IntoJobs for ($($name,)+) {
            #[allow(non_snake_case)]
            fn into_jobs(self) -> Result<Vec<Payload>> {
                let ($($name,)+) = self;
                Ok(vec![$(typed_job::encode_job(&$name)?),+])
            }
        }
    };
}

tuple_jobs!(A);
tuple_jobs!(A, B);
tuple_jobs!(A, B, C);
tuple_jobs!(A, B, C, D);
tuple_jobs!(A, B, C, D, E);
tuple_jobs!(A, B, C, D, E, F);
tuple_jobs!(A, B, C, D, E, F, G);
tuple_jobs!(A, B, C, D, E, F, G, H);
tuple_jobs!(A, B, C, D, E, F, G, H, I);
tuple_jobs!(A, B, C, D, E, F, G, H, I, J);
tuple_jobs!(A, B, C, D, E, F, G, H, I, J, K);
tuple_jobs!(A, B, C, D, E, F, G, H, I, J, K, L);

/// 链上首个派发的任务标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainDispatched {
    Job(JobId),
    Batch(super::BatchId),
}

/// 等待后派发首个任务，其余任务依次由 Worker 派发。
#[must_use = "必须等待任务链派发"]
pub struct PendingChain {
    jobs: Result<VecDeque<Payload>>,
    options: DispatchOptions,
    catches: Result<Vec<super::ChainCatchEntry>>,
}

pub fn chain<Kind>(jobs: impl IntoJobs<Kind>) -> PendingChain {
    PendingChain {
        jobs: jobs.into_jobs().map(VecDeque::from),
        options: DispatchOptions::default(),
        catches: Ok(Vec::new()),
    }
}

impl PendingChain {
    pub(super) fn into_batch_chain(self) -> Result<crate::bus::BatchChain> {
        let jobs = self.jobs?;
        if jobs.is_empty() || self.options.delay.is_some() {
            return Err(QueueError::InvalidPayload.into());
        }
        Ok(crate::bus::BatchChain {
            jobs,
            connection: self.options.connection,
            queue: self.options.queue,
            catches: self.catches?,
        })
    }

    pub fn then<Kind>(mut self, jobs: impl IntoJobs<Kind>) -> Self {
        self.jobs = self.jobs.and_then(|mut chain| {
            chain.extend(jobs.into_jobs()?);
            Ok(chain)
        });
        self
    }

    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.options.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.options.queue = Some(queue.into());
        self
    }

    pub fn delay(mut self, delay: impl Into<Moment>) -> Self {
        self.options = self.options.delay(delay.into());
        self
    }

    pub fn catch(mut self, callback: impl super::ChainCatch) -> Self {
        self.catches = self.catches.and_then(|mut callbacks| {
            callbacks.push(super::ChainCatchEntry::Typed(super::EncodedCallback::new(
                callback,
            )?));
            Ok(callbacks)
        });
        self
    }

    async fn send(self) -> Result<ChainDispatched> {
        let mut jobs = self.jobs?;
        let manager = QueueFacade::manager()?;
        manager.validate_chain_routes(&jobs, &self.options)?;
        let head = jobs
            .pop_front()
            .ok_or(QueueError::InvalidPayload)?
            .with_chain_route(&self.options)
            .with_chain(jobs, self.catches?);
        let options = head.first_chain_options(self.options);
        if let Some(id) = head.chained_batch.as_ref().and_then(|batch| batch.id) {
            if options.delay.is_some() {
                return Err(QueueError::InvalidPayload.into());
            }
            let (connection, queue) = manager.route_chain_step(&options)?;
            let send = move || async move {
                QueueFacade::manager()?
                    .execute_chained_batch(&head, &connection, &queue)
                    .await
            };
            if crate::database::Db::has_active_transaction()? {
                crate::database::Db::after_commit(move || async move {
                    send()
                        .await
                        .map_err(|source| crate::database::DatabaseError::AfterCommit {
                            source: Box::new(source),
                        })
                })
                .await?;
            } else {
                send().await?;
            }
            return Ok(ChainDispatched::Batch(id));
        }
        typed_job::dispatch_payload(head, options, false)
            .await
            .map(ChainDispatched::Job)
    }
}

impl IntoFuture for PendingChain {
    type Output = Result<ChainDispatched>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}
