use std::future::IntoFuture;

use futures_util::future::BoxFuture;

use super::{DispatchOptions, IntoJobs, JobId, Payload, QueueError, QueueFacade};
use crate::Result;

/// 批量派发独立任务，不创建批次记录。
#[must_use = "必须等待批量派发"]
pub struct PendingBulk {
    jobs: Result<Vec<Payload>>,
    options: DispatchOptions,
}

pub fn bulk<Kind>(jobs: impl IntoJobs<Kind>) -> PendingBulk {
    PendingBulk {
        jobs: jobs.into_jobs(),
        options: DispatchOptions::default(),
    }
}

impl PendingBulk {
    pub fn on_connection(mut self, connection: impl Into<String>) -> Self {
        self.options.connection = Some(connection.into());
        self
    }

    pub fn on_queue(mut self, queue: impl Into<String>) -> Self {
        self.options.queue = Some(queue.into());
        self
    }

    async fn send(self) -> Result<Vec<JobId>> {
        let jobs = self.jobs?;
        if jobs.iter().any(|job| job.chained_batch.is_some()) {
            return Err(QueueError::InvalidPayload.into());
        }
        let manager = QueueFacade::manager()?;
        let mut ids = Vec::with_capacity(jobs.len());
        let mut routed = Vec::with_capacity(jobs.len());
        for job in jobs {
            let mut options = self.options.clone();
            if options.queue.is_none() {
                options.queue.clone_from(&job.options().queue);
            }
            let (connection, queue) = manager.route_chain_step(&options)?;
            ids.push(job.uuid().parse::<JobId>()?);
            routed.push((connection, queue, job));
        }
        super::typed_job::dispatch_after_commit(move || async move {
            manager.send_bulk(routed).await?;
            Ok(())
        })
        .await?;
        Ok(ids)
    }
}

impl IntoFuture for PendingBulk {
    type Output = Result<Vec<JobId>>;
    type IntoFuture = BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}
