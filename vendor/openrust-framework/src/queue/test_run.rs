//! 在测试应用内运行单次类型化任务及批次回调。

use std::{future::IntoFuture, time::Duration};

use futures_util::future::BoxFuture;

use super::{
    BatchId, Callback, Catch, DispatchOptions, EncodedCallback, Finally, Job, JobContext, JobList,
    JobTypes, Point, QueueError, QueueFacade, Then, typed_job,
};
use crate::{Application, Error, Result, bus::BatchJob};

pub trait RunsJobs {
    fn job<J: Job>(&self, job: J) -> TestJob<J>;
    fn callback<C: Callback>(&self, callback: C) -> TestCallback<C>;
}

impl RunsJobs for Application {
    fn job<J: Job>(&self, job: J) -> TestJob<J> {
        TestJob {
            application: self.share(),
            job,
            attempt: 1,
            batch: None,
        }
    }

    fn callback<C: Callback>(&self, callback: C) -> TestCallback<C> {
        TestCallback {
            application: self.share(),
            callback,
            batch: Default::default(),
        }
    }
}

#[must_use = "必须等待测试任务执行"]
pub struct TestJob<J> {
    application: Application,
    job: J,
    attempt: u32,
    batch: Option<BatchId>,
}

impl<J: Job> TestJob<J> {
    pub fn attempt(mut self, number: u32) -> Self {
        self.attempt = number.max(1);
        self
    }
    pub fn in_batch(mut self) -> Self {
        self.batch = Some(BatchId::generate());
        self
    }

    async fn run(self) -> TestJobResult {
        let Self {
            mut application,
            job,
            attempt,
            batch,
        } = self;
        application.boot().await.expect("测试应用启动失败");
        application
            .scope(async move {
                let mut result = TestJobResult {
                    job: J::NAME,
                    outcome: Outcome::Succeeded,
                    chain: JobList::default(),
                    added: JobList::default(),
                    cancelled: false,
                };
                let mut payload = match typed_job::encode_job(&job) {
                    Ok(payload) => payload,
                    Err(error) => {
                        result.outcome = Outcome::Failed(error);
                        return result;
                    }
                };
                payload.debounce_id = None;
                payload.batch_id = batch.map(|id| id.to_string());
                let manager = QueueFacade::manager().expect("测试应用队列不可用");
                let (connection, queue) = manager
                    .route_chain_step(&DispatchOptions {
                        queue: payload.options().queue.clone(),
                        ..Default::default()
                    })
                    .expect("测试任务队列不可用");
                let mut context = JobContext {
                    connection,
                    queue,
                    attempts: attempt,
                    ..Default::default()
                };
                let execution = crate::errors::panic::catch(
                    false,
                    manager.fire_isolated_job(&mut context, &payload),
                )
                .await;
                result.cancelled = context.cancel_batch;
                result.outcome = match execution {
                    Err(error) => Outcome::Failed(error.into_error()),
                    Ok(Err(QueueError::MissingModel(_))) if payload.delete_when_missing_models => {
                        Outcome::Deleted
                    }
                    Ok(Err(error)) => Outcome::Failed(typed_job::job_error(&error)),
                    Ok(Ok(())) if context.release_after.is_some() => {
                        Outcome::Released(context.release_after.unwrap_or_default())
                    }
                    Ok(Ok(())) if context.deleted => Outcome::Deleted,
                    Ok(Ok(())) => Outcome::Succeeded,
                };
                if let Some(edit) = context.chain_update {
                    let mut jobs = vec![edit.next.clone()];
                    jobs.extend(
                        edit.next
                            .chain
                            .iter()
                            .flat_map(|chain| chain.remaining.iter().cloned()),
                    );
                    result.chain = JobList(jobs);
                }
                result.added = JobList(
                    context
                        .batch_additions
                        .into_iter()
                        .filter_map(|job| match job {
                            BatchJob::Job(payload) => Some(payload),
                            BatchJob::Chain(mut chain) => chain.pop_front(),
                            BatchJob::TypedChain(mut chain) => chain.jobs.pop_front(),
                        })
                        .collect(),
                );
                result
            })
            .await
    }
}

impl<J: Job> IntoFuture for TestJob<J> {
    type Output = TestJobResult;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run())
    }
}

#[derive(Debug)]
enum Outcome {
    Succeeded,
    Released(Duration),
    Deleted,
    Failed(Error),
}

#[derive(Debug)]
pub struct TestJobResult {
    job: &'static str,
    outcome: Outcome,
    chain: JobList,
    added: JobList,
    cancelled: bool,
}

impl TestJobResult {
    pub const fn chain(&self) -> &JobList {
        &self.chain
    }
    pub const fn added_to_batch(&self) -> &JobList {
        &self.added
    }
    pub const fn error(&self) -> Option<&Error> {
        if let Outcome::Failed(error) = &self.outcome {
            Some(error)
        } else {
            None
        }
    }
    #[track_caller]
    pub fn assert_chained<C: JobTypes>(&self) -> &Self {
        assert_eq!(self.chain.names(), C::names(), "任务 {} 的链不符", self.job);
        self
    }
    #[track_caller]
    pub fn assert_batch_cancelled(&self) -> &Self {
        assert!(self.cancelled, "任务 {} 未取消批次", self.job);
        self
    }
    #[track_caller]
    pub fn assert_succeeded(&self) -> &Self {
        assert!(
            matches!(self.outcome, Outcome::Succeeded),
            "任务 {} 结果：{:?}",
            self.job,
            self.outcome
        );
        self
    }
    #[track_caller]
    pub fn assert_released(&self) -> &Self {
        assert!(
            matches!(self.outcome, Outcome::Released(_)),
            "任务 {} 结果：{:?}",
            self.job,
            self.outcome
        );
        self
    }
    #[track_caller]
    pub fn assert_released_after(&self, delay: impl Into<crate::time::ExactDuration>) -> &Self {
        let delay: Duration = delay.into().into();
        assert!(
            matches!(self.outcome, Outcome::Released(actual) if actual == delay),
            "任务 {} 结果：{:?}",
            self.job,
            self.outcome
        );
        self
    }
    #[track_caller]
    pub fn assert_deleted(&self) -> &Self {
        assert!(
            matches!(self.outcome, Outcome::Deleted),
            "任务 {} 结果：{:?}",
            self.job,
            self.outcome
        );
        self
    }
    #[track_caller]
    pub fn assert_failed(&self) -> &Self {
        assert!(
            self.error().is_some(),
            "任务 {} 结果：{:?}",
            self.job,
            self.outcome
        );
        self
    }
    #[track_caller]
    pub fn assert_failed_with<E: std::error::Error + Send + Sync + 'static>(&self) -> &Self {
        let found = self.error().is_some_and(|error| {
            if error.downcast_ref::<E>().is_some() {
                return true;
            }
            error
                .chain()
                .any(|error| error.downcast_ref::<E>().is_some())
        });
        assert!(found, "任务 {} 错误类型不符：{:?}", self.job, self.outcome);
        self
    }
}

#[derive(Default)]
struct FakeBatch {
    name: Option<String>,
    total: Option<u64>,
    pending: Option<u64>,
    failed: Option<u64>,
    cancelled: bool,
}

#[must_use = "必须等待测试回调执行"]
pub struct TestCallback<C> {
    application: Application,
    callback: C,
    batch: FakeBatch,
}

enum CallbackMethod {
    Then,
    Catch(Error),
    Finally,
}

impl<C: Callback> TestCallback<C> {
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.batch.name = Some(name.into());
        self
    }
    pub const fn total_jobs(mut self, jobs: u64) -> Self {
        self.batch.total = Some(jobs);
        self
    }
    pub const fn pending_jobs(mut self, jobs: u64) -> Self {
        self.batch.pending = Some(jobs);
        self
    }
    pub const fn failed_jobs(mut self, jobs: u64) -> Self {
        self.batch.failed = Some(jobs);
        self
    }
    pub const fn cancelled(mut self) -> Self {
        self.batch.cancelled = true;
        self
    }
    async fn call(self, method: CallbackMethod) -> Result<()> {
        let Self {
            mut application,
            callback,
            batch,
        } = self;
        application.boot().await.expect("测试应用启动失败");
        application
            .scope(async move {
                let failed = batch
                    .failed
                    .unwrap_or(u64::from(matches!(method, CallbackMethod::Catch(_))));
                let pending = batch.pending.unwrap_or(failed);
                let total = batch.total.unwrap_or(1).max(pending).max(failed);
                let now = crate::time::clock_timestamp();
                let snapshot = crate::bus::Batch {
                    id: BatchId::generate().to_string(),
                    name: batch.name.unwrap_or_default(),
                    total_jobs: u32::try_from(total)?,
                    pending_jobs: u32::try_from(pending)?,
                    failed_jobs: u32::try_from(failed)?,
                    failed_job_ids: Vec::new(),
                    options: Default::default(),
                    cancelled_at: batch.cancelled.then_some(now),
                    created_at: now,
                    finished_at: (pending == failed).then_some(now),
                };
                let encoded = EncodedCallback::new(callback)?;
                let point = match &method {
                    CallbackMethod::Then => Point::Then(&snapshot),
                    CallbackMethod::Catch(error) => Point::Catch(Some(&snapshot), error),
                    CallbackMethod::Finally => Point::Finally(&snapshot),
                };
                encoded.run(point).await
            })
            .await
    }
}

impl<C: Then> TestCallback<C> {
    pub fn then(self) -> impl std::future::Future<Output = Result<()>> + Send {
        self.call(CallbackMethod::Then)
    }
}
impl<C: Catch> TestCallback<C> {
    pub fn catch(
        self,
        error: impl Into<Error>,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        self.call(CallbackMethod::Catch(error.into()))
    }
}
impl<C: Finally> TestCallback<C> {
    pub fn finally(self) -> impl std::future::Future<Output = Result<()>> + Send {
        self.call(CallbackMethod::Finally)
    }
}
