//! 持久化步骤、休眠、等待与收件箱。
// 源自固定上游，许可证见 LICENSE-UPSTREAM.md。
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::time::{Timestamp, ZonedDateTimeArithmetic};
use futures_util::future::BoxFuture;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::Instrument;

use super::ErasedStore;
use super::store::{Entry, EntryStatus, Kind, Lease, Waited};
use super::{RunId, Token};
use crate::errors::panic;
use crate::time::Moment;
use crate::time::clock_timestamp as now;
use crate::{Error, Result};
const TRIES: u32 = 3;
const BACKOFF: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(60)];
const INBOX_READS: u32 = 1000;
const VERSION_MARKER: &str = "__openrust_definition_version_v1";
const COMPENSATION_MARKER: &str = "__openrust_compensating_v1";
const COMPENSATION_STEP: &str = "__openrust_compensation_v1";
/// 持久化工作流的一次推进。
pub struct Run {
    id: RunId,
    lease: Lease,
    started_at: Timestamp,
    store: Arc<dyn ErasedStore>,
    workflow: &'static str,
    replacements: HashMap<String, String>,
    state: Mutex<State>,
    attributes: Mutex<BTreeMap<String, String>>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) version_pending: bool,
    pub(super) compensation_pending: bool,
    journal: HashMap<(Kind, String), Entry>,
    reached: HashSet<(Kind, String)>,
    sleeps: u32,
    waits: u32,
    active: usize,
    unnamed_sleeping: usize,
    suspended: bool,
    wake_at: Option<Timestamp>,
    passed: Option<String>,
    pub(super) ending: Option<Ending>,
}
#[derive(Debug)]
pub(super) enum Ending {
    Broken(Error),
    Store(Error),
    Lost,
}

impl Run {
    #[expect(
        clippy::too_many_arguments,
        reason = "internal constructor for one claimed advance"
    )]
    pub(super) fn new(
        id: RunId,
        lease: Lease,
        workflow: &'static str,
        started_at: Timestamp,
        store: Arc<dyn ErasedStore>,
        entries: Vec<Entry>,
        attributes: BTreeMap<String, String>,
        replacements: HashMap<String, String>,
    ) -> Self {
        let version_pending = entries
            .iter()
            .any(|entry| entry.kind == Kind::Step && entry.name == VERSION_MARKER);
        let compensation_pending = entries
            .iter()
            .any(|entry| entry.kind == Kind::Step && entry.name == COMPENSATION_MARKER);
        let journal = entries
            .into_iter()
            .map(|entry| ((entry.kind, entry.name.clone()), entry))
            .collect();

        Self {
            id,
            lease,
            started_at,
            store,
            workflow,
            replacements,
            state: Mutex::new(State {
                version_pending,
                compensation_pending,
                journal,
                ..State::default()
            }),
            attributes: Mutex::new(attributes),
        }
    }
    #[must_use]
    pub fn attributes(&self) -> BTreeMap<String, String> {
        self.attributes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    pub fn set_attribute(&self, name: impl Into<String>, value: impl Into<String>) {
        self.attributes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(name.into(), value.into());
    }
    #[must_use]
    pub const fn id(&self) -> RunId {
        self.id
    }
    #[must_use]
    pub const fn started_at(&self) -> Timestamp {
        self.started_at
    }
    /// 在第一项操作前选择定义版本。已有日志但尚未固定版本的运行沿用版本 1。
    pub async fn definition_version(&self, minimum: u32, current: u32) -> Result<u32> {
        let key = (Kind::Step, VERSION_MARKER.to_owned());
        let version = {
            let mut state = self.state();
            if minimum == 0
                || minimum > current
                || !state.reached.is_empty()
                || self.replacements.contains_key(VERSION_MARKER)
            {
                return Err(state.break_with(crate::error::fail(
                    "工作流定义版本必须在首个操作前声明一次，不能替换",
                )));
            }
            state.reached.insert(key.clone());
            state.version_pending = true;
            let recorded = state.journal.get(&key);
            let version = match recorded {
                Some(entry) if entry.status == EntryStatus::Completed && entry.tries == 0 => entry
                    .output
                    .as_deref()
                    .and_then(|value| serde_json::from_str::<u32>(value).ok()),
                Some(_) => None,
                None if state.journal.is_empty() => Some(current),
                None => Some(1),
            };
            let Some(version) = version.filter(|v| (minimum..=current).contains(v)) else {
                return Err(
                    state.break_with(crate::error::fail("工作流定义版本超出支持范围或日志无效"))
                );
            };
            if recorded.is_some() {
                state.version_pending = false;
                return Ok(version);
            }
            version
        };
        let mut marker = entry(Kind::Step, VERSION_MARKER, EntryStatus::Completed, now());
        marker.output = Some(version.to_string());
        marker.finished_at = Some(now());
        self.activate().record(marker).await;
        self.state().version_pending = false;
        Ok(version)
    }

    /// 读取已完成步骤的输出，供补偿操作核对实际完成的业务动作。
    pub fn completed_step<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let output = self
            .state()
            .journal
            .get(&(Kind::Step, name.to_owned()))
            .filter(|entry| entry.status == EntryStatus::Completed)
            .and_then(|entry| entry.output.clone());
        output.map(|value| decode(self, name, &value)).transpose()
    }

    /// 正向步骤最终失败后，先持久化方向，再将补偿作为一个可重试步骤执行。
    /// 补偿成功仍返回原步骤错误；人工重试不会重新进入正向流程。
    pub async fn compensate_on_failure<T, F, U>(&self, forward: F, undo: U) -> Result<T>
    where
        F: Future<Output = Result<T>> + Send,
        U: Future<Output = Result<()>> + Send,
    {
        let key = (Kind::Step, COMPENSATION_MARKER.to_owned());
        let marker = {
            let mut state = self.state();
            if state.version_pending
                || state
                    .reached
                    .iter()
                    .any(|(kind, name)| *kind != Kind::Step || name != VERSION_MARKER)
                || self.replacements.contains_key(COMPENSATION_MARKER)
                || self.replacements.contains_key(COMPENSATION_STEP)
            {
                return Err(state.break_with(crate::error::fail(
                    "补偿流程必须在版本确认后、业务步骤前声明一次，不能替换",
                )));
            }
            state.reached.insert(key.clone());
            state.journal.get(&key).cloned()
        };
        let failure = if let Some(marker) = marker {
            if marker.status != EntryStatus::Completed || marker.tries != 0 {
                return Err(self
                    .state()
                    .break_with(crate::error::fail("工作流补偿标记无效")));
            }
            let (name, message): (String, String) = decode(
                self,
                COMPENSATION_MARKER,
                marker.output.as_deref().unwrap_or_default(),
            )?;
            StepFailed::new(&name, message)
        } else {
            let error = match forward.await {
                Ok(value) => return Ok(value),
                Err(error) => error,
            };
            let Some(failure) = error.downcast_ref::<StepFailed>().cloned() else {
                return Err(error);
            };
            {
                let state = self.state();
                if state.ending.is_some()
                    || state.is_busy()
                    || state.suspended
                    || state
                        .journal
                        .get(&(Kind::Step, failure.step.clone()))
                        .is_none_or(|e| e.status != EntryStatus::Failed)
                {
                    return Err(error);
                }
            }
            let mut marker = entry(
                Kind::Step,
                COMPENSATION_MARKER,
                EntryStatus::Completed,
                now(),
            );
            marker.output = Some(serde_json::to_string(&(failure.step(), failure.error()))?);
            marker.finished_at = Some(now());
            self.activate().record(marker).await;
            failure
        };
        self.state().compensation_pending = false;
        let mut step = self.step(COMPENSATION_STEP, undo);
        step.compensation = true;
        step.await?;
        Err(failure.into())
    }

    pub fn step<W>(&self, name: impl Into<String>, work: W) -> Step<'_, W> {
        Step {
            compensation: false,
            run: self,
            name: name.into(),
            work,
            tries: TRIES,
            backoff: BACKOFF.to_vec(),
            timeout: None,
        }
    }
    pub fn sleep(&self, span: impl Into<ZonedDateTimeArithmetic>) -> Sleep<'_> {
        Sleep {
            run: self,
            until: Until::After(exact_duration(span)),
            name: None,
        }
    }
    pub fn sleep_until(&self, time: impl Into<Timestamp>) -> Sleep<'_> {
        Sleep {
            run: self,
            until: Until::At(time.into()),
            name: None,
        }
    }
    pub fn wait_for<T>(&self, token: impl Into<Token<T>>) -> Wait<'_, T> {
        let token = token.into();

        Wait {
            run: self,
            kind: Kind::Wait,
            name: token.as_str().to_owned(),
            token,
            number: 1,
            value: PhantomData,
        }
    }
    pub fn wait<T>(&self) -> Wait<'_, T> {
        self.wait_for(self.generate_token("a wait", "wait_for"))
    }
    pub fn inbox_for<T>(&self, token: impl Into<Token<T>>) -> Inbox<'_, T> {
        Inbox {
            run: self,
            token: token.into(),
            reads: 0,
            received: 0,
            value: PhantomData,
        }
    }
    pub fn inbox<T>(&self) -> Inbox<'_, T> {
        self.inbox_for(self.generate_token("an inbox", "inbox_for"))
    }
    fn generate_token<T>(&self, what: &str, method: &str) -> Token<T> {
        let mut state = self.state();
        if state.active > 0 || state.suspended {
            let error = crate::error::fail(format!(
                "the workflow `{}` makes {what} without a token while another operation is running: \
                     give it a token, as in `run.{method}::<T>(\"..\")`",
                self.workflow
            ));
            state.ending.get_or_insert(Ending::Broken(error));
        }
        state.waits += 1;

        Token::new(format!("{}.{}", self.id, state.waits))
    }
    #[doc(hidden)]
    pub async fn __prepare<T>(&self, resolve: impl Future<Output = Result<T>>) -> Result<T> {
        let _active = self.activate();

        resolve.await
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
    fn activate(&self) -> Active<'_> {
        self.state().active += 1;

        Active(Some(self))
    }
    async fn reach(&self, kind: Kind, name: &str, unnamed_sleep: bool) -> Result<Option<Entry>> {
        if self.state().is_halted() {
            return std::future::pending().await;
        }
        let mut state = self.state();
        if let Some(Ending::Broken(error)) = &state.ending {
            return Err(error.clone());
        }
        if state.compensation_pending {
            return Err(state.break_with(crate::error::fail("工作流必须继续已记录的补偿流程")));
        }
        if state.version_pending
            || (kind == Kind::Step && matches!(name, VERSION_MARKER | COMPENSATION_MARKER))
        {
            return Err(state.break_with(crate::error::fail("工作流必须先确认已记录的定义版本")));
        }
        let overlaps = if unnamed_sleep {
            state.active > 0 || state.suspended
        } else {
            state.unnamed_sleeping > 0
        };
        if overlaps {
            let error = crate::error::fail(format!(
                "the workflow `{}` has a sleep that overlaps another operation: name it, as in \
                     `run.sleep(..).named(\"..\")`",
                self.workflow
            ));
            return Err(state.break_with(error));
        }
        if !state.reached.insert((kind, name.to_owned())) {
            let what = match kind {
                Kind::Step => format!("the step `{name}` runs twice: give each step its own name"),
                Kind::Sleep => {
                    format!("the sleep `{name}` is reached twice: give each sleep its own name")
                }
                Kind::Wait => {
                    format!("the token `{name}` is waited for twice: give each wait its own token")
                }
                Kind::Inbox => format!(
                    "the inbox read `{name}` is reached twice: read each token's inbox once"
                ),
            };
            let error = crate::error::fail(format!("the workflow `{}` {what}", self.workflow));
            return Err(state.break_with(error));
        }

        Ok(state.journal.get(&(kind, name.to_owned())).cloned())
    }
    fn pass(&self, kind: Kind, name: &str) {
        self.state().passed = Some(format!("{} `{name}`", kind.as_str()));
    }

    pub(super) fn passed(&self) -> Option<String> {
        self.state().passed.clone()
    }
    fn end(&self, ending: Ending) -> Error {
        let error = match &ending {
            Ending::Broken(error) | Ending::Store(error) => error.clone(),
            Ending::Lost => crate::error::fail("the workflow advance lost its lease"),
        };
        self.state().ending.get_or_insert(ending);

        error
    }
    async fn suspend<T>(&self, wake_at: Option<Timestamp>, unnamed_sleep: bool) -> T {
        {
            let mut state = self.state();
            state.suspended = true;
            if unnamed_sleep {
                state.unnamed_sleeping += 1;
            }
            if let Some(wake_at) = wake_at {
                state.wake_at = Some(
                    state
                        .wake_at
                        .map_or(wake_at, |earliest| earliest.min(wake_at)),
                );
            }
        }

        std::future::pending().await
    }
}

impl State {
    fn is_halted(&self) -> bool {
        matches!(self.ending, Some(Ending::Lost | Ending::Store(_)))
    }

    fn break_with(&mut self, error: Error) -> Error {
        self.ending.get_or_insert(Ending::Broken(error.clone()));

        error
    }
    pub(super) const fn is_busy(&self) -> bool {
        self.active > 0
    }

    pub(super) const fn suspension(&self) -> Option<Option<Timestamp>> {
        if self.suspended {
            Some(self.wake_at)
        } else {
            None
        }
    }
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Run")
            .field("id", &self.id)
            .field("workflow", &self.workflow)
            .finish_non_exhaustive()
    }
}

struct Active<'a>(Option<&'a Run>);

impl Active<'_> {
    async fn halt<T>(&mut self, ending: Ending) -> T {
        if let Some(run) = self.0 {
            run.state().ending.get_or_insert(ending);
        }
        self.deactivate();
        std::future::pending().await
    }

    async fn record(&mut self, entry: Entry) {
        let run = self.0.expect("仅活动操作可以写入工作流日志");
        if run.state().is_halted() {
            self.deactivate();
            return std::future::pending().await;
        }
        let written = run.store.record(run.id, &run.lease, entry.clone()).await;
        self.leased(written).await;
        let halted = {
            let mut state = run.state();
            state
                .journal
                .insert((entry.kind, entry.name.clone()), entry);
            state.is_halted()
        };
        if halted {
            self.deactivate();
            std::future::pending().await
        }
    }

    async fn leased(&mut self, written: Result<bool>) {
        match written {
            Ok(true) => {}
            Ok(false) => self.halt(Ending::Lost).await,
            Err(error) => self.halt(Ending::Store(error)).await,
        }
    }

    fn deactivate(&mut self) {
        if let Some(run) = self.0.take() {
            run.state().active -= 1;
        }
    }
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.deactivate();
    }
}

fn exact_duration(span: impl Into<ZonedDateTimeArithmetic>) -> Duration {
    let start = now().to_zoned(jiff::tz::TimeZone::UTC);
    start
        .checked_add(span)
        .ok()
        .and_then(|end| Duration::try_from(end.timestamp().duration_since(start.timestamp())).ok())
        .unwrap_or_default()
}

fn later(time: Timestamp, after: Duration) -> Timestamp {
    time.checked_add(after).unwrap_or(Timestamp::MAX)
}

fn entry(kind: Kind, name: &str, status: EntryStatus, started_at: Timestamp) -> Entry {
    Entry {
        kind,
        name: name.to_owned(),
        status,
        tries: 0,
        output: None,
        error: None,
        wake_at: None,
        started_at,
        finished_at: None,
    }
}
#[must_use = "a step does nothing unless awaited"]
pub struct Step<'r, W> {
    compensation: bool,
    run: &'r Run,
    name: String,
    work: W,
    tries: u32,
    backoff: Vec<Duration>,
    timeout: Option<Duration>,
}

impl<W> fmt::Debug for Step<'_, W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Step")
            .field("name", &self.name)
            .field("tries", &self.tries)
            .finish_non_exhaustive()
    }
}

impl<W> Step<'_, W> {
    pub fn tries(mut self, tries: u32) -> Self {
        self.tries = tries.max(1);
        self
    }
    pub fn backoff(
        mut self,
        delays: impl IntoIterator<Item = impl Into<ZonedDateTimeArithmetic>>,
    ) -> Self {
        self.backoff = delays.into_iter().map(exact_duration).collect();
        self
    }
    pub fn timeout(mut self, timeout: impl Into<ZonedDateTimeArithmetic>) -> Self {
        self.timeout = Some(exact_duration(timeout));
        self
    }
}

impl<'r, W, T> IntoFuture for Step<'r, W>
where
    W: IntoFuture<Output = Result<T>> + Send + 'r,
    W::IntoFuture: Send + 'r,
    T: Serialize + DeserializeOwned + Send + 'r,
{
    type Output = Result<T>;
    type IntoFuture = BoxFuture<'r, Result<T>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run())
    }
}

impl<'r, W, T> Step<'r, W>
where
    W: IntoFuture<Output = Result<T>> + Send + 'r,
    W::IntoFuture: Send + 'r,
    T: Serialize + DeserializeOwned + Send + 'r,
{
    async fn run(self) -> Result<T> {
        let Self {
            compensation,
            run,
            name,
            work,
            tries: max_tries,
            backoff,
            timeout,
        } = self;
        if !compensation && name == COMPENSATION_STEP {
            return Err(run
                .state()
                .break_with(crate::error::fail("不能使用工作流补偿保留步骤名")));
        }
        let recorded = run.reach(Kind::Step, &name, false).await?;
        let mut tried = 0;
        if let Some(recorded) = &recorded {
            match recorded.status {
                EntryStatus::Completed => {
                    run.pass(Kind::Step, &name);
                    return decode(run, &name, recorded.output.as_deref().unwrap_or("null"));
                }
                EntryStatus::Failed => {
                    run.pass(Kind::Step, &name);
                    return Err(
                        StepFailed::new(&name, recorded.error.clone().unwrap_or_default()).into(),
                    );
                }
                EntryStatus::Pending => match recorded.wake_at {
                    Some(wake_at) if wake_at > now() => {
                        return run.suspend(Some(wake_at), false).await;
                    }
                    _ => tried = recorded.tries,
                },
            }
        }
        let started_at = recorded
            .as_ref()
            .map_or_else(now, |recorded| recorded.started_at);

        let mut active = run.activate();
        let tries = tried + 1;
        let (output, tries) = match run.replacements.get(&name) {
            Some(replacement) => (decode(run, &name, replacement), tried),
            None => (attempt(run, &name, tries, timeout, work).await, tries),
        };
        let mut entry = entry(Kind::Step, &name, EntryStatus::Completed, started_at);
        entry.tries = tries;
        match output {
            Ok(value) => {
                entry.output = Some(serde_json::to_string(&value)?);
                entry.finished_at = Some(now());
                active.record(entry).await;
                run.pass(Kind::Step, &name);

                Ok(value)
            }
            Err(error) => {
                let message = format!("{error:#}");
                entry.error = Some(message.clone());
                if error.is::<Fatal>() || tries >= max_tries {
                    entry.status = EntryStatus::Failed;
                    entry.finished_at = Some(now());
                    active.record(entry).await;
                    run.pass(Kind::Step, &name);

                    return Err(StepFailed::new(&name, message).into());
                }

                let wake_at = match error.downcast_ref::<RetryAfter>() {
                    Some(RetryAfter { at, .. }) => {
                        Timestamp::try_from(at.time()).unwrap_or(Timestamp::MAX)
                    }
                    None => later(now(), backoff_after(&backoff, tries)),
                };
                tracing::warn!(
                    target: "workflow",
                    run = %run.id,
                    workflow = run.workflow,
                    step = %name,
                    attempt = tries,
                    error = %message,
                    "工作流步骤失败，将再次尝试",
                );

                entry.status = EntryStatus::Pending;
                entry.wake_at = Some(wake_at);
                active.record(entry).await;
                drop(active);

                run.suspend(Some(wake_at), false).await
            }
        }
    }
}
fn backoff_after(backoff: &[Duration], tries: u32) -> Duration {
    let index = usize::try_from(tries.saturating_sub(1)).unwrap_or(usize::MAX);

    backoff
        .get(index)
        .or_else(|| backoff.last())
        .copied()
        .unwrap_or_default()
}
async fn attempt<W, T>(
    run: &Run,
    name: &str,
    tries: u32,
    timeout: Option<Duration>,
    work: W,
) -> Result<T>
where
    W: IntoFuture<Output = Result<T>>,
{
    let span = tracing::info_span!(
        target: "workflow",
        "step",
        workflow.run = %run.id,
        workflow.name = run.workflow,
        workflow.step = %name,
        workflow.attempt = i64::from(tries),
        otel.name = %format_args!("step {name}"),
        sentry.name = %format_args!("step {name}"),
        sentry.op = "workflow.step",
        otel.status_code = tracing::field::Empty,
    );
    let current = CurrentStep {
        key: format!("{}:{name}", run.id),
        name: name.to_owned(),
        attempt: tries,
    };
    let work = CURRENT_STEP.scope(current, work.into_future());
    let limited = async move {
        match timeout {
            Some(limit) => tokio::time::timeout(limit, work).await.unwrap_or_else(|_| {
                Err(crate::error::fail(format!(
                    "the step ran longer than its timeout of {}",
                    crate::time::ExactDuration::from(limit)
                )))
            }),
            None => work.await,
        }
    };

    let output = panic::catch(false, limited)
        .instrument(span.clone())
        .await
        .map_err(|error| error.into_error())?;
    if let Err(error) = &output {
        span.record("otel.status_code", "ERROR");
        tracing::debug!(parent: &span, error = %error, "工作流步骤执行失败");
    }

    output
}

tokio::task_local! {
    static CURRENT_STEP: CurrentStep;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentStep {
    key: String,
    name: String,
    attempt: u32,
}

impl CurrentStep {
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[must_use]
    pub const fn attempt(&self) -> u32 {
        self.attempt
    }
}
#[must_use]
#[track_caller]
pub fn current_step() -> CurrentStep {
    CURRENT_STEP
        .try_with(Clone::clone)
        .unwrap_or_else(|_| panic!("current_step() 必须在工作流步骤中调用"))
}

fn decode<T: DeserializeOwned>(run: &Run, name: &str, output: &str) -> Result<T> {
    serde_json::from_str(output).map_err(|error| {
        run.end(Ending::Broken(crate::error::fail(format!(
            "the step `{name}` of the workflow `{}` recorded a value that doesn't decode as `{}`: {error}",
            run.workflow,
            std::any::type_name::<T>()
        ))))
    })
}

#[derive(Debug, Clone, Copy)]
enum Until {
    After(Duration),
    At(Timestamp),
}
#[derive(Debug)]
#[must_use = "a sleep does nothing unless awaited"]
pub struct Sleep<'r> {
    run: &'r Run,
    until: Until,
    name: Option<String>,
}

impl Sleep<'_> {
    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    async fn run(self) -> Result<()> {
        let run = self.run;
        let unnamed = self.name.is_none();
        let name = self.name.unwrap_or_else(|| {
            let mut state = run.state();
            state.sleeps += 1;
            format!("sleep {}", state.sleeps)
        });
        let recorded = run.reach(Kind::Sleep, &name, unnamed).await?;

        let mut active = run.activate();
        let wake_at = match &recorded {
            Some(recorded) if recorded.status == EntryStatus::Completed => {
                run.pass(Kind::Sleep, &name);
                return Ok(());
            }
            Some(recorded) => recorded.wake_at.unwrap_or_else(now),
            None => {
                let started_at = now();
                let wake_at = match self.until {
                    Until::After(duration) => later(started_at, duration),
                    Until::At(time) => time,
                };
                let mut entry = entry(Kind::Sleep, &name, EntryStatus::Pending, started_at);
                entry.wake_at = Some(wake_at);
                active.record(entry).await;
                wake_at
            }
        };
        if wake_at > now() {
            drop(active);
            return run.suspend(Some(wake_at), unnamed).await;
        }

        let started_at = recorded.map_or(wake_at, |recorded| recorded.started_at);
        let mut entry = entry(Kind::Sleep, &name, EntryStatus::Completed, started_at);
        entry.wake_at = Some(wake_at);
        entry.finished_at = Some(now());
        active.record(entry).await;
        run.pass(Kind::Sleep, &name);

        Ok(())
    }
}

impl<'r> IntoFuture for Sleep<'r> {
    type Output = Result<()>;
    type IntoFuture = BoxFuture<'r, Result<()>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.run())
    }
}
#[derive(Debug)]
#[must_use = "a wait does nothing unless awaited"]
pub struct Wait<'r, T> {
    run: &'r Run,
    token: Token<T>,
    kind: Kind,
    name: String,
    number: u32,
    value: PhantomData<fn() -> T>,
}

impl<'r, T> Wait<'r, T> {
    #[must_use]
    pub const fn token(&self) -> &Token<T> {
        &self.token
    }
    pub fn resume_url(&self, value: impl Into<T>) -> Result<super::ResumeUrl>
    where
        T: Serialize,
    {
        super::resume_url(&self.token, value.into())
    }
    pub fn webhook_url(&self) -> Result<super::ResumeUrl> {
        super::webhook_url(&self.token)
    }
    pub fn timeout(self, span: impl Into<ZonedDateTimeArithmetic>) -> TimedWait<'r, T> {
        TimedWait {
            wait: self,
            timeout: exact_duration(span),
        }
    }
}

impl<'r, T: DeserializeOwned + Send + 'r> IntoFuture for Wait<'r, T> {
    type Output = Result<T>;
    type IntoFuture = BoxFuture<'r, Result<T>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let value = wait(&self, None).await?;
            let value = value
                .ok_or_else(|| crate::error::fail("the wait has no timeout, but timed out"))?;

            decode_value(self.run, &self.name, &value)
        })
    }
}
#[derive(Debug)]
#[must_use = "a wait does nothing unless awaited"]
pub struct TimedWait<'r, T> {
    wait: Wait<'r, T>,
    timeout: Duration,
}

impl<'r, T: DeserializeOwned + Send + 'r> IntoFuture for TimedWait<'r, T> {
    type Output = Result<Option<T>>;
    type IntoFuture = BoxFuture<'r, Result<Option<T>>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            match wait(&self.wait, Some(self.timeout)).await? {
                Some(value) => decode_value(self.wait.run, &self.wait.name, &value).map(Some),
                None => Ok(None),
            }
        })
    }
}
async fn wait<T>(wait: &Wait<'_, T>, timeout: Option<Duration>) -> Result<Option<String>> {
    let Wait {
        run,
        token,
        kind,
        name,
        number,
        ..
    } = wait;
    let (run, kind) = (*run, *kind);
    let recorded = run.reach(kind, name, false).await?;
    if let Some(recorded) = recorded
        .as_ref()
        .filter(|recorded| recorded.status == EntryStatus::Completed)
    {
        run.pass(kind, name);
        return Ok(recorded.output.clone());
    }

    let mut active = run.activate();
    let (started_at, wake_at) = match &recorded {
        Some(recorded) => (recorded.started_at, recorded.wake_at),
        None => {
            let started_at = now();
            let mut entry = entry(kind, name, EntryStatus::Pending, started_at);
            entry.wake_at = timeout.map(|timeout| later(started_at, timeout));
            active.record(entry.clone()).await;
            (started_at, entry.wake_at)
        }
    };
    let token = token.as_str();
    let value = match run.store.wait(run.id, &run.lease, token, *number).await {
        Ok(Waited::Value(value)) => Some(value),
        Ok(Waited::Waiting) => None,
        Ok(Waited::Lost) => return active.halt(Ending::Lost).await,
        Ok(Waited::Taken(owner)) => {
            let error = crate::error::fail(format!(
                "the workflow `{}` waits for the token `{token}`, which the unfinished run `{owner}` owns: \
                     give each run its own token, such as one with the record's ID",
                run.workflow
            ));
            return Err(run.end(Ending::Broken(error)));
        }
        Err(error) => return active.halt(Ending::Store(error)).await,
    };
    if value.is_none() {
        if wake_at.is_none_or(|wake_at| wake_at > now()) {
            drop(active);
            return run.suspend(wake_at, false).await;
        }
        active
            .leased(run.store.stop_waiting(run.id, &run.lease, token).await)
            .await;
    }

    let mut entry = entry(kind, name, EntryStatus::Completed, started_at);
    entry.output = value.clone();
    entry.wake_at = wake_at;
    entry.finished_at = Some(now());
    active.record(entry).await;
    run.pass(kind, name);

    Ok(value)
}
#[derive(Debug)]
pub struct Inbox<'r, T> {
    run: &'r Run,
    token: Token<T>,
    reads: u32,
    received: u32,
    value: PhantomData<fn() -> T>,
}

impl<'r, T> Inbox<'r, T> {
    #[must_use]
    pub const fn token(&self) -> &Token<T> {
        &self.token
    }
    pub fn resume_url(&self, value: impl Into<T>) -> Result<super::ResumeUrl>
    where
        T: Serialize,
    {
        super::resume_url(&self.token, value.into())
    }
    pub fn webhook_url(&self) -> Result<super::ResumeUrl> {
        super::webhook_url(&self.token)
    }
    #[expect(
        clippy::should_implement_trait,
        reason = "a read is a durable wait to await, which may time out, not an iterator's item"
    )]
    pub fn next(&mut self) -> Wait<'r, T> {
        if self.reads > 0 {
            let previous = (Kind::Inbox, read_name(self.token.as_str(), self.reads));
            let state = self.run.state();
            if state
                .journal
                .get(&previous)
                .is_some_and(|read| read.status == EntryStatus::Completed && read.output.is_some())
            {
                self.received += 1;
            }
        }
        self.reads += 1;
        if self.reads > INBOX_READS {
            let error = crate::error::fail(format!(
                "the workflow `{}` reads the inbox `{}` more than {INBOX_READS} times",
                self.run.workflow, self.token
            ));
            self.run.state().ending.get_or_insert(Ending::Broken(error));
        }

        Wait {
            run: self.run,
            token: self.token.clone(),
            kind: Kind::Inbox,
            name: read_name(self.token.as_str(), self.reads),
            number: self.received + 1,
            value: PhantomData,
        }
    }
}
fn read_name(token: &str, read: u32) -> String {
    format!("{token} #{read}")
}

fn decode_value<T: DeserializeOwned>(run: &Run, token: &str, value: &str) -> Result<T> {
    serde_json::from_str(value).map_err(|error| {
        crate::error::fail(format!(
            "the value resumed for the token `{token}` of the workflow `{}` doesn't decode as `{}`: {error}",
            run.workflow,
            std::any::type_name::<T>()
        ))
    })
}
pub fn fatal(error: impl Into<Error>) -> Error {
    let error = error.into();
    let status = error.status();

    Error::new(status, Fatal(format!("{error:#}")))
}
#[derive(Debug, Clone)]
struct Fatal(String);
impl fmt::Display for Fatal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Fatal {}
pub fn retry_after(when: impl Into<Moment>, error: impl Into<Error>) -> Error {
    let error = error.into();
    let status = error.status();

    Error::new(
        status,
        RetryAfter {
            at: when.into(),
            message: format!("{error:#}"),
        },
    )
}
#[derive(Debug, Clone)]
struct RetryAfter {
    at: Moment,
    message: String,
}
impl fmt::Display for RetryAfter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for RetryAfter {}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepFailed {
    step: String,
    error: String,
}
impl fmt::Display for StepFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "步骤 {} 失败：{}", self.step, self.error)
    }
}
impl std::error::Error for StepFailed {}

impl StepFailed {
    fn new(step: &str, error: String) -> Self {
        Self {
            step: step.to_owned(),
            error,
        }
    }
    #[must_use]
    pub fn step(&self) -> &str {
        &self.step
    }
    #[must_use]
    pub fn error(&self) -> &str {
        &self.error
    }
}
