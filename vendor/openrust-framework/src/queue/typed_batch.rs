//! 类型化批次构建及持久化查询。

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use std::{fmt, future::IntoFuture, str::FromStr};

use super::{Batch, Callback, Catch, EncodedCallback, Finally, Job, QueueFacade, Then, typed_job};
use crate::{
    Result,
    bus::{self, BatchJob},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BatchId(uuid::Uuid);

impl BatchId {
    #[doc(hidden)]
    pub fn generate() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl fmt::Display for BatchId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for BatchId {
    type Err = uuid::Error;
    fn from_str(id: &str) -> std::result::Result<Self, Self::Err> {
        id.parse().map(Self)
    }
}

pub async fn find_batch(id: BatchId) -> Result<Option<Batch>> {
    Ok(bus::Bus::find_batch(&id.to_string()).await?)
}

pub async fn cancel_batch(id: BatchId) -> Result<()> {
    bus::Bus::cancel_batch(&id.to_string()).await?;
    Ok(())
}

pub trait IntoBatchJob: sealed::Sealed<()> {
    #[doc(hidden)]
    fn into_chain(self) -> Result<BatchJob>;
}

pub trait IntoBatchJobs<Kind = ()>: sealed::Sealed<Kind> {
    #[doc(hidden)]
    fn into_chains(self) -> Result<Vec<BatchJob>>;
}

mod sealed {
    pub trait Sealed<Kind> {}
}

impl<J: Job> sealed::Sealed<()> for J {}
impl<J: Job> IntoBatchJob for J {
    fn into_chain(self) -> Result<BatchJob> {
        Ok(BatchJob::Job(typed_job::encode_job(&self)?))
    }
}

impl<J: Job> IntoBatchJobs for J {
    fn into_chains(self) -> Result<Vec<BatchJob>> {
        Ok(vec![self.into_chain()?])
    }
}

impl sealed::Sealed<()> for super::PendingChain {}
impl IntoBatchJob for super::PendingChain {
    fn into_chain(self) -> Result<BatchJob> {
        Ok(BatchJob::TypedChain(self.into_batch_chain()?))
    }
}
impl IntoBatchJobs for super::PendingChain {
    fn into_chains(self) -> Result<Vec<BatchJob>> {
        Ok(vec![self.into_chain()?])
    }
}

#[doc(hidden)]
pub enum Iterable {}
impl<I: IntoIterator<Item: IntoBatchJob>> sealed::Sealed<Iterable> for I {}
impl<I: IntoIterator<Item: IntoBatchJob>> IntoBatchJobs<Iterable> for I {
    fn into_chains(self) -> Result<Vec<BatchJob>> {
        self.into_iter().map(IntoBatchJob::into_chain).collect()
    }
}

macro_rules! tuple_jobs {
    ($($name:ident),+) => {
        impl<$($name: IntoBatchJob),+> sealed::Sealed<()> for ($($name,)+) {}
        impl<$($name: IntoBatchJob),+> IntoBatchJobs for ($($name,)+) {
            #[allow(non_snake_case)]
            fn into_chains(self) -> Result<Vec<BatchJob>> {
                let ($($name,)+) = self;
                Ok(vec![$($name.into_chain()?),+])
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

/// 等待后派发整个批次，并返回批次 ID。
#[derive(Debug)]
#[must_use = "必须等待任务批次派发"]
pub struct PendingBatch {
    id: BatchId,
    spec: Result<bus::PendingBatch>,
}

pub fn batch<Kind>(jobs: impl IntoBatchJobs<Kind>) -> PendingBatch {
    PendingBatch {
        id: BatchId::generate(),
        spec: jobs.into_chains().map(|jobs| bus::PendingBatch {
            jobs,
            name: String::new(),
            options: Default::default(),
            dispatched_callbacks: Default::default(),
        }),
    }
}

impl PendingBatch {
    pub(super) fn into_chain_payload(self) -> Result<super::Payload> {
        Ok(bus::ChainedBatch::typed_payload(self.id, self.spec?)?)
    }
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.spec = self.spec.map(|spec| spec.name(name));
        self
    }
    pub fn on_connection(mut self, name: impl Into<String>) -> Self {
        self.spec = self.spec.map(|spec| spec.on_connection(name));
        self
    }
    pub fn on_queue(mut self, name: impl Into<String>) -> Self {
        self.spec = self.spec.map(|spec| spec.on_queue(name));
        self
    }
    pub fn allow_failures(mut self) -> Self {
        self.spec = self.spec.map(bus::PendingBatch::allow_failures);
        self
    }
    pub fn then(self, callback: impl Then) -> Self {
        self.add_callback("then", callback)
    }
    pub fn catch(self, callback: impl Catch) -> Self {
        self.add_callback("catch", callback)
    }
    pub fn finally(self, callback: impl Finally) -> Self {
        self.add_callback("finally", callback)
    }

    fn add_callback(mut self, phase: &str, callback: impl Callback) -> Self {
        self.spec = self.spec.and_then(|mut spec| {
            let callback = EncodedCallback::new(callback)?;
            let encoded = serde_json::to_value(&callback)?;
            spec.dispatched_callbacks
                .entry(phase.to_owned())
                .or_default()
                .push(callback);
            let callbacks = spec
                .options
                .entry(phase.to_owned())
                .or_insert_with(|| serde_json::Value::Array(Vec::new()));
            callbacks
                .as_array_mut()
                .expect("callback array")
                .push(encoded);
            Ok(spec)
        });
        self
    }

    async fn send(self) -> Result<BatchId> {
        let id = self.id;
        let spec = self.spec?;
        let send = move || async move {
            QueueFacade::manager()?
                .dispatch_typed_batch(id, spec)
                .await
                .map(drop)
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
        Ok(id)
    }
}

impl IntoFuture for PendingBatch {
    type Output = Result<BatchId>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}
