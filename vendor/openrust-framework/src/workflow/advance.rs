//! 领取租约、驱动日志重放、保存推进结果。
// 基于固定上游实现，许可证见 LICENSE-UPSTREAM.md。

use std::{
    collections::HashMap,
    future::{Future, poll_fn},
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Poll, Wake, Waker},
    time::Duration,
};

use futures_util::future::BoxFuture;
use jiff::Timestamp;
use tracing::Instrument as _;

use super::{
    __Registration, ErasedStore, Run, RunId, Status,
    events::{RunCompleted, RunFailed},
    run::Ending,
    store::{Claim, Lease, Outcome, RunRecord},
};
use crate::{Error, Result, errors::panic, fail, support::facades::Event};

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct WorkflowContext {
    logged: crate::log::LogContext,
    hidden: crate::log::LogContext,
}

/// 工作流使用应用时钟，测试中跟随冻结时间。
pub fn now() -> Timestamp {
    crate::time::clock_timestamp()
}

/// 保存启动请求的公开与隐藏上下文。
pub fn encode_context(context: &crate::log::context::Repository) -> Result<String> {
    Ok(serde_json::to_string(&WorkflowContext {
        logged: context.all(),
        hidden: context.all_hidden(),
    })?)
}

const LEASE: Duration = Duration::from_secs(60);
const HELD_RETRY: Duration = Duration::from_secs(10);

pub(super) struct AdvanceJob;

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(untagged)]
enum AdvancePayload {
    Scheduled { run_id: RunId, wake_at: Timestamp },
    Immediate(RunId),
}

impl AdvanceJob {
    pub(super) const NAME: &'static str = "workflow.advance.v1";
}

impl crate::contracts::queue::JobHandler for AdvanceJob {
    fn handle<'a>(
        &'a self,
        context: &'a mut crate::queue::JobContext<'_>,
        payload: &'a crate::queue::Payload,
    ) -> crate::queue::QueueFuture<'a, crate::queue::QueueResult<()>> {
        Box::pin(async move {
            let data = serde_json::from_value(payload.data().clone()).map_err(|_| {
                context.fail_without_retry();
                crate::queue::QueueError::InvalidPayload
            })?;
            let (id, wake_at) = match data {
                AdvancePayload::Scheduled { run_id, wake_at } => (run_id, Some(wake_at)),
                AdvancePayload::Immediate(run_id) => (run_id, None),
            };
            match advance_run(id, wake_at, HashMap::new()).await {
                Ok(Advanced::Failed(error)) => Err(context.settled_error(error)),
                Ok(outcome) => advance_job(id, wake_at, outcome)
                    .await
                    .map_err(crate::queue::execution_error),
                Err(error) => Err(crate::queue::execution_error(error)),
            }
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/workflow/advance/standalone.rs"]
mod unit_tests;

async fn advance_job(id: RunId, scheduled_for: Option<Timestamp>, outcome: Advanced) -> Result<()> {
    match outcome {
        Advanced::Waiting {
            wake_at,
            schedule: true,
            workflow,
            connection,
            queue,
        } => schedule(id, &workflow, &connection, &queue, wake_at).await,
        Advanced::Held => {
            if let Some(run) = super::store().await?.find(id).await?
                && run.accepts_wakeup(scheduled_for)
            {
                let at = now().checked_add(HELD_RETRY).ok();
                enqueue(
                    id,
                    &run.workflow,
                    &run.connection,
                    &run.queue,
                    at,
                    scheduled_for,
                )
                .await?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

pub(super) async fn schedule(
    id: RunId,
    workflow: &str,
    connection: &str,
    queue: &str,
    at: Option<Timestamp>,
) -> Result<()> {
    enqueue(id, workflow, connection, queue, at, at).await
}

async fn enqueue(
    id: RunId,
    workflow: &str,
    connection: &str,
    queue: &str,
    at: Option<Timestamp>,
    scheduled_for: Option<Timestamp>,
) -> Result<()> {
    use crate::queue::{DispatchOptions, JobOptions, Payload, QueueFacade};
    let manager = QueueFacade::manager()?;
    let due = at.filter(|at| *at > now());
    if due.is_some() && manager.connection_is_synchronous(Some(connection))? {
        return Ok(());
    }
    let data = scheduled_for.map_or(AdvancePayload::Immediate(id), |wake_at| {
        AdvancePayload::Scheduled {
            run_id: id,
            wake_at,
        }
    });
    let payload = Payload::new(AdvanceJob::NAME, data)?
        .with_display_name(format!("workflow {workflow}"))
        .with_options(JobOptions {
            max_tries: Some(10),
            timeout: Some(Duration::from_secs(3600)),
            backoff: vec![
                Duration::from_secs(1),
                Duration::from_secs(10),
                Duration::from_secs(60),
            ],
            ..JobOptions::default()
        });
    let mut options = DispatchOptions {
        connection: Some(connection.to_owned()),
        queue: Some(queue.to_owned()),
        ..DispatchOptions::default()
    };
    if let Some(at) = due {
        options = options.delay(at);
    }
    manager.dispatch(payload, options, None).await?;
    Ok(())
}

/// 单次推进的持久化结果。
#[derive(Debug)]
pub enum Advanced {
    Held,
    Ended,
    Waiting {
        wake_at: Option<Timestamp>,
        schedule: bool,
        workflow: String,
        connection: String,
        queue: String,
    },
    Completed,
    Failed(Error),
    Lost,
}

/// 领取并推进工作流一次。
pub async fn advance(id: RunId, replacements: HashMap<String, String>) -> Result<Advanced> {
    advance_run(id, None, replacements).await
}

async fn advance_run(
    id: RunId,
    scheduled_for: Option<Timestamp>,
    replacements: HashMap<String, String>,
) -> Result<Advanced> {
    let context = crate::log::context::Context::repository()?;
    let store = super::store().await?;
    // 队列可能提前交付定时任务。尚未到期时不要领取租约或执行工作流第一步。
    if let Some(deadline) = scheduled_for.filter(|deadline| *deadline > now()) {
        let Some(run) = store.find(id).await? else {
            return Ok(Advanced::Ended);
        };
        if run.status.has_ended() {
            return Ok(Advanced::Ended);
        }
        if run.wake_at != Some(deadline) {
            return Ok(Advanced::Lost);
        }
        return Ok(Advanced::Waiting {
            wake_at: Some(deadline),
            schedule: true,
            workflow: run.workflow,
            connection: run.connection,
            queue: run.queue,
        });
    }
    let claimed_at = tokio::time::Instant::now();
    let (record, entries, lease) = match store.claim_for(id, LEASE, scheduled_for).await? {
        Claim::Claimed {
            run,
            entries,
            lease,
        } => (*run, entries, lease),
        Claim::Held => return Ok(Advanced::Held),
        Claim::Ended => return Ok(Advanced::Ended),
        Claim::Superseded => return Ok(Advanced::Lost),
    };
    let span = tracing::info_span!(
        target: "workflow",
        "workflow",
        workflow.run = %id,
        workflow.name = %record.workflow,
        otel.name = %format_args!("workflow {}", record.workflow),
        sentry.name = %format_args!("workflow {}", record.workflow),
        sentry.op = "workflow",
    );
    let saved: WorkflowContext = serde_json::from_str(&record.context).unwrap_or_default();
    context
        .scope(
            async {
                // 每次推进都重建启动时的上下文，退出作用域后还原 Worker 原有值。
                context.flush();
                context.add_many(saved.logged);
                context.add_many_hidden(saved.hidden);
                advance_claimed(
                    store,
                    record,
                    entries,
                    lease,
                    scheduled_for,
                    replacements,
                    claimed_at,
                )
                .await
            },
            Default::default(),
            Default::default(),
        )
        .instrument(span)
        .await
}

async fn advance_claimed(
    store: Arc<dyn ErasedStore>,
    record: RunRecord,
    entries: Vec<super::store::Entry>,
    lease: Lease,
    scheduled_for: Option<Timestamp>,
    replacements: HashMap<String, String>,
    mut last_renewal: tokio::time::Instant,
) -> Result<Advanced> {
    let id = record.id;
    let registration = match __Registration::find(&record.workflow) {
        Ok(registration) => registration,
        Err(error) => return fail_run(&*store, &record, &lease, None, error).await,
    };
    let run = Arc::new(Run::new(
        id,
        lease.clone(),
        registration.name,
        record.created_at,
        Arc::clone(&store),
        entries,
        record.attributes.clone(),
        replacements,
    ));
    let restored = renewing(
        &*store,
        &run,
        &lease,
        &mut last_renewal,
        (registration.handle)(record.input.clone(), Arc::clone(&run)),
    )
    .await?;
    let handle = match restored {
        Some(Ok(handle)) => handle,
        Some(Err(error)) => {
            return fail_run(&*store, &record, &lease, Some(registration), error).await;
        }
        None => return Ok(Advanced::Lost),
    };
    let handle = Box::pin(async move {
        panic::catch(false, handle)
            .await
            .map_err(|error| error.into_error())?
    });
    let Some(driven) = renewing(
        &*store,
        &run,
        &lease,
        &mut last_renewal,
        drive(&run, handle),
    )
    .await?
    else {
        return Ok(Advanced::Lost);
    };
    let mut ending = run.state().ending.take();
    if ending.is_none() && run.state().compensation_pending {
        ending = Some(Ending::Broken(crate::error::fail(
            "工作流未继续已记录的补偿流程",
        )));
    }
    if ending.is_none() && run.state().version_pending {
        ending = Some(Ending::Broken(crate::error::fail(
            "工作流未确认已记录的定义版本",
        )));
    }
    let now = now();
    let attributes = run.attributes();
    if attributes != record.attributes && !matches!(ending, Some(Ending::Store(_) | Ending::Lost)) {
        match store.set_attributes(id, &lease, attributes).await {
            Ok(true) => {}
            Ok(false) => ending = Some(Ending::Lost),
            Err(error) => ending = Some(Ending::Store(error)),
        }
    }
    match (ending, driven) {
        (Some(Ending::Store(error)), _) => {
            // 队列会重试原通知。保留它的到期时间，避免领取时误判为已改期。
            let wake_at = Some(scheduled_for.unwrap_or(now));
            let _ = store
                .release(id, &lease, Outcome::Waiting { wake_at }, now)
                .await;
            Err(error)
        }
        (Some(Ending::Lost), _) => Ok(Advanced::Lost),
        (Some(Ending::Broken(error)), _) | (None, Driven::Returned(Err(error))) => {
            fail_run(&*store, &record, &lease, Some(registration), error).await
        }
        (None, Driven::Returned(Ok(output))) => {
            if !store
                .release(id, &lease, Outcome::Completed { output }, now)
                .await?
            {
                return Ok(Advanced::Lost);
            }
            emit(RunCompleted {
                run_id: id,
                workflow: record.workflow.clone(),
            })
            .await;
            Ok(Advanced::Completed)
        }
        (None, Driven::Suspended(wake_at)) => {
            if !store
                .release(id, &lease, Outcome::Waiting { wake_at }, now)
                .await?
            {
                return Ok(Advanced::Lost);
            }
            let queued = record.wake_at == wake_at
                && wake_at.is_some_and(|wake_at| {
                    wake_at > now
                        && scheduled_for.is_none_or(|scheduled_for| scheduled_for < wake_at)
                });
            Ok(Advanced::Waiting {
                wake_at,
                schedule: wake_at.is_some() && !queued,
                workflow: record.workflow,
                connection: record.connection,
                queue: record.queue,
            })
        }
        (None, Driven::Outside) => {
            let after = run.passed().map_or_else(
                || "首个操作之前".to_owned(),
                |passed| format!("{passed} 之后"),
            );
            let error = fail(format!(
                "工作流 {} 在 {after} 等待步骤之外的操作，请将 I/O 放入 run.step",
                record.workflow
            ));
            fail_run(&*store, &record, &lease, Some(registration), error).await
        }
    }
}

async fn fail_run(
    store: &dyn ErasedStore,
    record: &RunRecord,
    lease: &Lease,
    registration: Option<&__Registration>,
    error: Error,
) -> Result<Advanced> {
    if !store
        .release(
            record.id,
            lease,
            Outcome::Failed {
                error: format!("{error:#}"),
            },
            now(),
        )
        .await?
    {
        return Ok(Advanced::Lost);
    }
    crate::report(error.clone());
    if let Some(registration) = registration {
        match panic::catch(false, (registration.failed)(record.input.clone(), &error)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => crate::report(error),
            Err(error) => crate::report(error.into_error()),
        }
    }
    emit(RunFailed {
        run_id: record.id,
        workflow: record.workflow.clone(),
        error: error.clone(),
    })
    .await;
    Ok(Advanced::Failed(error))
}

async fn emit(event: impl crate::contracts::events::Event) {
    match panic::catch(false, Event::dispatch(event)).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => crate::report(error),
        Err(error) => crate::report(error.into_error()),
    }
}

async fn renewing<F: Future>(
    store: &dyn ErasedStore,
    run: &Run,
    lease: &Lease,
    last: &mut tokio::time::Instant,
    future: F,
) -> Result<Option<F::Output>> {
    let mut future = pin!(future);
    let period = LEASE / 3;
    loop {
        // 恢复输入和执行共享同一租期。进程暂停后先复核所有权，再轮询业务代码。
        let deadline = *last + LEASE;
        let renew_at = *last + period;
        let mut timer = pin!(tokio::time::sleep_until(renew_at));
        let ready = poll_fn(|cx| {
            if tokio::time::Instant::now() >= renew_at || timer.as_mut().poll(cx).is_ready() {
                Poll::Ready(None)
            } else {
                future.as_mut().poll(cx).map(Some)
            }
        })
        .await;
        if let Some(output) = ready {
            return Ok(Some(output));
        }
        let started = tokio::time::Instant::now();
        if started >= deadline {
            return Err(
                std::io::Error::new(std::io::ErrorKind::TimedOut, "工作流租约已超时").into(),
            );
        }
        if tokio::time::timeout_at(deadline, store.renew(run.id(), lease, LEASE)).await?? {
            *last = started;
            continue;
        }
        if store
            .find(run.id())
            .await?
            .is_some_and(|record| record.status == Status::Cancelled)
        {
            // 取消后让已开始的步骤收尾，并在工作流操作边界停止推进。
            run.state().ending.get_or_insert(Ending::Lost);
            return Ok(Some(future.await));
        }
        return Ok(None);
    }
}

enum Driven {
    Returned(Result<String>),
    Suspended(Option<Timestamp>),
    Outside,
}

/// Poll 至工作流返回，或所有当前操作停止推进。
fn drive<'a>(
    run: &'a Run,
    mut handle: BoxFuture<'static, Result<String>>,
) -> impl Future<Output = Driven> + Send + 'a {
    poll_fn(move |cx| {
        loop {
            let flag = Arc::new(Flag {
                woken: AtomicBool::new(false),
                waker: cx.waker().clone(),
            });
            let waker = Waker::from(Arc::clone(&flag));
            if let Poll::Ready(output) = handle
                .as_mut()
                .poll(&mut std::task::Context::from_waker(&waker))
            {
                return Poll::Ready(Driven::Returned(output));
            }
            let state = run.state();
            if state.is_busy() {
                return Poll::Pending;
            }
            if state.ending.is_none() && flag.woken.load(Ordering::Acquire) {
                continue;
            }
            return Poll::Ready(match state.suspension() {
                Some(wake_at) => Driven::Suspended(wake_at),
                None => Driven::Outside,
            });
        }
    })
}

struct Flag {
    woken: AtomicBool,
    waker: Waker,
}

impl Wake for Flag {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.woken.store(true, Ordering::Release);
        self.waker.wake_by_ref();
    }
}
