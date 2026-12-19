//! 以 Queueable 为输入契约的原生任务。

use super::{
    DispatchOptions, IntoJobs, JobContext, JobOptions, MissingModels, Payload, QueueError,
    QueueFuture, QueueManager, QueueResult, Queueable, chain_edit::ChainEdits,
};
use crate::{
    Error, Result,
    contracts::queue::JobHandler,
    time::{ExactDuration, Moment},
};
use futures_util::future::BoxFuture;
use std::{
    fmt,
    future::{Future, IntoFuture},
    marker::PhantomData,
    str::FromStr,
    sync::{Arc, Mutex},
    time::Duration,
};

/// Worker 停止超时任务时传给类型化失败回调的错误。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobTimedOut {
    after: Duration,
}

impl JobTimedOut {
    pub fn after(&self) -> ExactDuration {
        self.after.into()
    }
}

impl fmt::Display for JobTimedOut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "队列任务运行超过时限 {}", self.after())
    }
}

impl std::error::Error for JobTimedOut {}

/// 按稳定名称注册并从载荷恢复的任务。
pub trait Job: Queueable {
    const NAME: &'static str;

    fn options() -> JobOptions {
        JobOptions::new()
    }

    fn middleware(&self) -> super::MiddlewareGroup {
        super::MiddlewareGroup::new()
    }

    fn unique_id(&self) -> String {
        String::new()
    }

    fn debounce_id(&self) -> String {
        String::new()
    }

    fn handle(self, attempt: &Attempt) -> impl Future<Output = Result<()>> + Send;

    fn failed(self, _error: &Error, _attempt: &Attempt) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }

    fn dispatch(self) -> PendingDispatch<Self> {
        dispatch(self)
    }

    fn dispatch_sync(self) -> impl Future<Output = Result<()>> + Send {
        dispatch_sync(self)
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct JobId(uuid::Uuid);

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.hyphenated().fmt(f)
    }
}

impl FromStr for JobId {
    type Err = uuid::Error;
    fn from_str(id: &str) -> std::result::Result<Self, Self::Err> {
        id.parse().map(Self)
    }
}

/// 任务一次执行的上下文与处理器请求的结果。
#[derive(Debug)]
pub struct Attempt {
    id: JobId,
    name: &'static str,
    connection: String,
    queue: String,
    number: u32,
    batch: Option<super::BatchId>,
    effects: Mutex<Effects>,
}

#[derive(Debug, Default)]
struct Effects {
    requested: Option<Requested>,
    chain: ChainEdits,
    batch_additions: Vec<crate::bus::BatchJob>,
    cancel_batch: bool,
}

#[derive(Debug)]
enum Requested {
    Release(Duration),
    Delete,
    Fail(Error),
    Settle(Error),
}

impl Attempt {
    fn new<J: Job>(context: &JobContext<'_>, payload: &Payload) -> QueueResult<Self> {
        Ok(Self {
            id: payload
                .uuid()
                .parse()
                .map_err(|_| QueueError::InvalidPayload)?,
            name: J::NAME,
            connection: context.connection().to_owned(),
            queue: context.queue().to_owned(),
            number: context.attempts(),
            batch: payload
                .batch_id()
                .map(str::parse)
                .transpose()
                .map_err(|_| QueueError::InvalidPayload)?,
            effects: Mutex::new(Effects::default()),
        })
    }
    pub const fn id(&self) -> JobId {
        self.id
    }
    pub const fn name(&self) -> &'static str {
        self.name
    }
    pub fn connection(&self) -> &str {
        &self.connection
    }
    pub fn queue(&self) -> &str {
        &self.queue
    }
    pub const fn number(&self) -> u32 {
        self.number
    }

    pub const fn batch_id(&self) -> Option<super::BatchId> {
        self.batch
    }

    /// 在本次任务成功后向所属批次加入任务或任务链。
    pub fn add_to_batch<Kind>(&self, jobs: impl super::IntoBatchJobs<Kind>) {
        if self.batch.is_none() {
            self.fail(crate::fail(format!("任务 {} 不属于批次", self.name)));
            return;
        }
        match jobs.into_chains() {
            Ok(jobs) => self.effects().batch_additions.extend(jobs),
            Err(error) => self.fail(error),
        }
    }

    /// 本次尝试结束时取消所属批次。
    pub fn cancel_batch(&self) {
        self.effects().cancel_batch = true;
    }
    pub fn release(&self, delay: impl Into<ExactDuration>) {
        self.request(Requested::Release(delay.into().into()));
    }
    pub fn delete(&self) {
        self.request(Requested::Delete);
    }
    pub fn fail(&self, error: impl Into<Error>) {
        self.request(Requested::Fail(error.into()));
    }

    /// 任务已自行记录失败，队列只结束本次执行，不重复处理失败。
    #[doc(hidden)]
    pub fn fail_settled(&self, error: Error) {
        self.request(Requested::Settle(error));
    }

    /// 将单个或多个任务按顺序加入剩余链的前面。
    pub fn prepend_to_chain<Kind>(&self, jobs: impl IntoJobs<Kind>) {
        match jobs.into_jobs() {
            Ok(jobs) => self.effects().chain.prepend_jobs(jobs),
            Err(error) => self.fail(error),
        }
    }

    /// 将单个或多个任务加入链的尾部。
    pub fn append_to_chain<Kind>(&self, jobs: impl IntoJobs<Kind>) {
        match jobs.into_jobs() {
            Ok(jobs) => self.effects().chain.append_jobs(jobs),
            Err(error) => self.fail(error),
        }
    }

    fn request(&self, requested: Requested) {
        // 旧错误的析构可能再次访问尝试状态，必须在释放锁后执行。
        let previous = self.effects().requested.replace(requested);
        drop(previous);
    }

    fn effects(&self) -> std::sync::MutexGuard<'_, Effects> {
        self.effects
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/queue/typed_job/standalone.rs"]
mod unit_tests;

#[doc(hidden)]
pub struct __Registration {
    pub(super) name: &'static str,
    pub(super) type_name: fn() -> &'static str,
    handler: fn() -> Arc<dyn JobHandler>,
}

impl __Registration {
    pub const fn new<J: Job>() -> Self {
        Self {
            name: J::NAME,
            type_name: std::any::type_name::<J>,
            handler: || Arc::new(Handler::<J>(PhantomData)),
        }
    }
}

inventory::collect!(__Registration);

pub(super) fn register(manager: &QueueManager) -> QueueResult<()> {
    for registration in inventory::iter::<__Registration> {
        manager.register(registration.name, (registration.handler)())?;
    }
    Ok(())
}

pub(crate) fn register_typed_listener<J: Job>(manager: &QueueManager) -> QueueResult<()> {
    manager.register(J::NAME, Arc::new(Handler::<J>(PhantomData)))
}

struct Handler<J>(PhantomData<fn() -> J>);

pub(crate) fn execution(error: Error) -> QueueError {
    QueueError::Execution {
        source: Arc::from(Box::<dyn std::error::Error + Send + Sync>::from(error)),
    }
}

pub(super) fn rate_limit(error: &QueueError) -> Option<crate::rate_limit::TooManyAttempts> {
    let QueueError::Execution { source } = error else {
        return None;
    };
    if let Some(limit) = source.downcast_ref::<crate::rate_limit::TooManyAttempts>() {
        return Some(limit.clone());
    }
    Error::from_boxed_ref(source.as_ref())?
        .downcast_ref::<crate::rate_limit::TooManyAttempts>()
        .cloned()
}

pub(super) fn timeout_cause(after: Duration) -> QueueError {
    execution(JobTimedOut { after }.into())
}

pub(super) fn failure_error(error: &QueueError, timeout: Option<Duration>) -> Error {
    match (error, timeout) {
        (QueueError::Timeout, Some(after)) => JobTimedOut { after }.into(),
        _ => job_error(error),
    }
}

pub(super) fn job_error(error: &QueueError) -> Error {
    if let QueueError::MissingModels(missing) = error {
        return missing.clone().into();
    }
    if let QueueError::Execution { source } = error
        && let Some(original) = Error::from_boxed_ref(source.as_ref())
    {
        return original;
    }
    error.clone().into()
}

async fn restore<J: Job>(context: &mut JobContext<'_>, payload: &Payload) -> QueueResult<J> {
    match J::__restore(payload.data().clone()).await {
        Ok(job) => Ok(job),
        Err(error) => {
            if let Some(missing) = error.downcast_ref::<MissingModels>() {
                return Err(QueueError::MissingModels(missing.clone()));
            }
            // 只对载荷格式错误停止重试，恢复模型时的临时查询错误仍可重试。
            if error
                .downcast_ref::<super::queueable::Undecodable>()
                .is_some()
            {
                context.fail_without_retry();
            }
            Err(execution(error))
        }
    }
}

impl<J: Job> JobHandler for Handler<J> {
    fn unique_job(&self, payload: &Payload) -> Option<super::UniqueJob> {
        let ttl = payload.options().unique_for?;
        Some(super::UniqueJob {
            id: payload.unique_id.clone()?,
            for_seconds: (ttl != std::time::Duration::MAX).then(|| {
                ttl.as_secs()
                    .saturating_add(u64::from(ttl.subsec_nanos() != 0))
            }),
            ..Default::default()
        })
    }

    fn queue_subject_type(&self) -> &'static str {
        std::any::type_name::<J>()
    }

    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let job = restore::<J>(context, payload).await?;
            let attempt = Arc::new(Attempt::new::<J>(context, payload)?);
            let middleware = job.middleware();
            let active = Arc::clone(&attempt);
            let window = payload
                .options()
                .max_wait
                .and_then(|_| payload.debounce_id.clone());
            let result = middleware
                .run(
                    Arc::clone(&attempt),
                    Box::pin(async move {
                        if let Some(id) = window {
                            super::debounce::running(J::NAME, &id, active.id()).await;
                        }
                        job.handle(&active).await
                    }),
                )
                .await;
            let Effects {
                requested,
                chain,
                batch_additions,
                cancel_batch,
            } = std::mem::take(&mut *attempt.effects());
            context.cancel_batch = cancel_batch;
            // 单次测试记录尝试提出的操作；Worker 只在成功或删除后提交这些操作。
            if let Some(recorded) = &mut context.test_chain {
                *recorded = chain.into_job_list();
                context.batch_additions = batch_additions;
            } else if result.is_ok() && matches!(requested, Some(Requested::Delete) | None) {
                context.chain_edits = chain;
                context.batch_additions = batch_additions;
            }
            match (requested, result) {
                (Some(Requested::Fail(error)), _) => {
                    context.fail_without_retry();
                    Err(execution(error))
                }
                (_, Err(error)) => Err(execution(error)),
                (Some(Requested::Settle(error)), Ok(())) => Err(context.settled_error(error)),
                (Some(Requested::Release(delay)), Ok(())) => {
                    context.release(delay);
                    Ok(())
                }
                (requested @ (Some(Requested::Delete) | None), Ok(())) => {
                    context.deleted = matches!(requested, Some(Requested::Delete));
                    Ok(())
                }
            }
        })
    }

    fn failed<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
        error: &'a QueueError,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let job = match restore::<J>(context, payload).await {
                Ok(job) => job,
                Err(_) if context.fail_without_retry_requested() => return Ok(()),
                Err(error) => return Err(error),
            };
            let attempt = Attempt::new::<J>(context, payload)?;
            job.failed(&failure_error(error, context.failure_timeout), &attempt)
                .await
                .map_err(execution)
        })
    }
}

/// 构造类型化派发，等待后才执行。
pub fn dispatch<J: Job>(job: J) -> PendingDispatch<J> {
    PendingDispatch {
        job,
        options: DispatchOptions::default(),
        group: None,
        deduplication_id: None,
        display_name: None,
    }
}

/// 在当前进程中使用同步队列执行任务。
pub async fn dispatch_sync<J: Job>(job: J) -> Result<()> {
    dispatch(job)
        .on_connection("sync")
        .send(true)
        .await
        .map(drop)
}

pub(super) fn encode_job<J: Job>(job: &J) -> Result<Payload> {
    let settings = J::options();
    let mut rows = super::__queueable::ModelRows::default();
    let data = super::__queueable::store("job", J::NAME, job, &mut rows)?;
    let mut payload = Payload::new(J::NAME, data)?;
    payload.dispatched_rows = Some(Arc::new(rows));
    if !settings.fail_when_missing_models {
        payload = payload.delete_when_missing_models();
    }
    if settings.unique_for.is_some() {
        payload.unique_id = Some(job.unique_id());
    }
    if settings.debounce_for.is_some() {
        payload.debounce_id = Some(job.debounce_id());
    }
    Ok(payload.with_options(settings))
}

/// 事务外立即执行，事务内仅在成功提交后执行。
pub async fn after_commit<F, Fut>(work: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    if !crate::database::Db::has_active_transaction()? {
        return work().await;
    }
    register_after_commit(work).await
}

async fn register_after_commit<F, Fut>(work: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    crate::database::Db::after_commit(move || async move {
        work()
            .await
            .map_err(|error| crate::database::DatabaseError::AfterCommit {
                source: error.into(),
            })
    })
    .await?;
    Ok(())
}

/// 固定等待派发时的字段，实际发送时仍由驱动执行原有上下文钩子。
pub(super) async fn dispatch_after_commit<F, Fut>(send: F) -> Result<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    use crate::log::context::{Context, DehydratedContext};

    if !crate::database::Db::has_active_transaction()? {
        return send().await;
    }
    let snapshot = DehydratedContext::from_repository(Context::repository()?.as_ref());
    register_after_commit(move || async move {
        let repository = Context::repository()?;
        repository
            .scope(
                async {
                    // scope 默认合并当前字段，必须隔离派发后才加入的值。
                    repository.flush();
                    snapshot.fill(&repository);
                    // 只在提交后构造发送任务，避免将其状态逐层嵌入事务回调。
                    Box::pin(send()).await
                },
                Default::default(),
                Default::default(),
            )
            .await
    })
    .await
}

pub(super) async fn dispatch_payload(
    payload: Payload,
    options: DispatchOptions,
    immediate: bool,
) -> Result<JobId> {
    if immediate {
        let id = payload.uuid().parse()?;
        super::debounce::dispatch(payload, options).await?;
        return Ok(id);
    }
    let route = super::QueueFacade::manager()?.route_chain_step(&options)?;
    dispatch_routed(payload, options, route).await
}

async fn dispatch_routed(
    payload: Payload,
    mut options: DispatchOptions,
    (connection, queue): (String, String),
) -> Result<JobId> {
    let id = payload.uuid().parse()?;
    options.connection = Some(connection);
    options.queue = Some(queue);
    dispatch_after_commit(move || async move {
        super::debounce::dispatch(payload, options).await?;
        Ok(())
    })
    .await?;
    Ok(id)
}

/// 每轮调度在借用时固定应用、目标和任务内容，避免首次轮询时读到其他配置。
pub fn dispatch_borrowed<J: Job>(
    job: &J,
    connection: Option<&str>,
    queue: Option<&str>,
    caller: &'static std::panic::Location<'static>,
) -> BoxFuture<'static, Result<JobId>> {
    use futures_util::TryFutureExt;

    let scope = crate::task::CapturedScope::capture();
    let route = super::QueueFacade::manager().and_then(|manager| {
        manager.route_delivery(connection, queue.or(J::options().queue.as_deref()))
    });
    let payload = encode_job(job);
    let pending = async move {
        let route = route?;
        dispatch_routed(payload?, DispatchOptions::default(), route).await
    }
    .map_err(move |error| error.at(caller));
    match scope {
        Some(scope) => Box::pin(scope.bind(pending)),
        None => Box::pin(pending),
    }
}

fn use_default_queue(options: &mut DispatchOptions, payload: &Payload) {
    if options.queue.is_none() {
        options.queue.clone_from(&payload.options().queue);
    }
}

#[must_use = "必须等待任务派发"]
pub struct PendingDispatch<J> {
    job: J,
    options: DispatchOptions,
    group: Option<String>,
    deduplication_id: Option<String>,
    display_name: Option<String>,
}

impl<J: Job> PendingDispatch<J> {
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
    pub fn on_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }
    pub fn deduplication_id(mut self, id: impl Into<String>) -> Self {
        self.deduplication_id = Some(id.into());
        self
    }
    pub fn with_deduplication_id(self, id: impl Into<String>) -> Self {
        self.deduplication_id(id)
    }
    pub fn display_name(mut self, name: impl Into<String>) -> Self {
        self.display_name = Some(name.into());
        self
    }

    async fn send(mut self, immediate: bool) -> Result<JobId> {
        let mut payload = encode_job(&self.job)?;
        use_default_queue(&mut self.options, &payload);
        if immediate {
            payload.debounce_id = None;
            payload.unique_id = None;
        }
        if let Some(group) = self.group {
            payload = payload.on_group(group);
        }
        if let Some(id) = self.deduplication_id {
            payload = payload.with_deduplication_id(id);
        }
        if let Some(name) = self.display_name {
            payload = payload.with_display_name(name);
        }
        dispatch_payload(payload, self.options, immediate).await
    }
}

impl<J: Job> IntoFuture for PendingDispatch<J> {
    type Output = Result<JobId>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send(false))
    }
}
