//! 工作流存储契约及运行记录。
// 上游来源及许可见 ../../THIRD_PARTY_NOTICES.md。
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::time::Duration;

use jiff::Timestamp;

use super::{RunId, Status};
use crate::Result;

mod database;
mod memory;
pub use database::DatabaseStore;
pub use memory::MemoryStore;

/// 新建运行及启动时领取的 token。
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct NewRun {
    pub id: RunId,
    pub workflow: String,
    pub input: String,
    pub context: String,
    pub connection: String,
    pub queue: String,
    pub created_at: Timestamp,
    pub wake_at: Timestamp,
    pub attributes: BTreeMap<String, String>,
    pub unique: Option<String>,
    pub purge: bool,
    pub tokens: Vec<String>,
}

impl NewRun {
    #[doc(hidden)]
    #[must_use]
    pub fn __starting(
        id: RunId,
        workflow: String,
        input: String,
        context: String,
        (connection, queue): (String, String),
        now: Timestamp,
    ) -> Self {
        Self {
            id,
            workflow,
            input,
            context,
            connection,
            queue,
            created_at: now,
            wake_at: now,
            attributes: BTreeMap::new(),
            unique: None,
            purge: false,
            tokens: Vec::new(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Created {
    Saved,
    Existing(RunId),
    Taken { token: String, owner: RunId },
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Waited {
    Value(String),
    Waiting,
    Taken(RunId),
    Lost,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Delivery {
    NotFound,
    Queued(RunId),
    Due(RunId),
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct RunRecord {
    pub id: RunId,
    pub workflow: String,
    pub input: String,
    pub context: String,
    pub connection: String,
    pub queue: String,
    pub status: Status,
    pub output: Option<String>,
    pub error: Option<String>,
    pub wake_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub attributes: BTreeMap<String, String>,
    pub purge: bool,
}

#[cfg(test)]
#[path = "../../tests/unit/workflow/store/standalone.rs"]
mod unit_tests;

impl RunRecord {
    pub(super) fn accepts_wakeup(&self, scheduled_for: Option<Timestamp>) -> bool {
        // 即时通知不受定时排期限制，但不能重新唤醒已结束的运行。
        !self.status.has_ended() && (scheduled_for.is_none() || self.wake_at == scheduled_for)
    }

    #[must_use]
    pub fn new(run: NewRun) -> Self {
        Self {
            id: run.id,
            workflow: run.workflow,
            input: run.input,
            context: run.context,
            connection: run.connection,
            queue: run.queue,
            status: Status::Pending,
            output: None,
            error: None,
            wake_at: Some(run.wake_at),
            created_at: run.created_at,
            finished_at: None,
            attributes: run.attributes,
            purge: run.purge,
        }
    }
    pub fn end(&mut self, outcome: Outcome, now: Timestamp) {
        match outcome {
            Outcome::Waiting { wake_at } => {
                self.status = Status::Waiting;
                self.wake_at = wake_at;
            }
            Outcome::Completed { output } => {
                self.status = Status::Completed;
                self.output = Some(output);
                self.wake_at = None;
                self.finished_at = Some(now);
            }
            Outcome::Failed { error } => {
                self.status = Status::Failed;
                self.error = Some(error);
                self.wake_at = None;
                self.finished_at = Some(now);
            }
        }
        if self.purge && self.status.has_ended() {
            self.forget_data();
        }
    }
    pub fn cancel(&mut self, reason: Option<String>, now: Timestamp) {
        self.status = Status::Cancelled;
        self.wake_at = None;
        self.finished_at = Some(now);
        if self.purge {
            self.forget_data();
        }
        self.error = reason;
    }
    fn forget_data(&mut self) {
        self.input = PURGED_INPUT.to_owned();
        self.context = PURGED_CONTEXT.to_owned();
        self.output = None;
        self.error = None;
    }
}
pub(super) const PURGED_INPUT: &str = "null";
const PURGED_CONTEXT: &str = "{}";
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Kind {
    Step,
    Sleep,
    Wait,
    Inbox,
}

impl Kind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Sleep => "sleep",
            Self::Wait => "wait",
            Self::Inbox => "inbox",
        }
    }
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "step" => Some(Self::Step),
            "sleep" => Some(Self::Sleep),
            "wait" => Some(Self::Wait),
            "inbox" => Some(Self::Inbox),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EntryStatus {
    Pending,
    Completed,
    Failed,
}

impl EntryStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "pending" => Some(Self::Pending),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub status: EntryStatus,
    pub tries: u32,
    pub output: Option<String>,
    pub error: Option<String>,
    pub wake_at: Option<Timestamp>,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl Entry {
    /// 建立尚未完成的工作流日志条目。
    pub fn pending(kind: Kind, name: impl Into<String>, started_at: Timestamp) -> Self {
        Self {
            kind,
            name: name.into(),
            status: EntryStatus::Pending,
            tries: 0,
            output: None,
            error: None,
            wake_at: None,
            started_at,
            finished_at: None,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Lease(String);

impl Lease {
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
    #[must_use]
    pub fn generate() -> Self {
        Self(uuid::Uuid::now_v7().to_string())
    }
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Lease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Lease {
    fn as_ref(&self) -> &str {
        &self.0
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Claim {
    Claimed {
        run: Box<RunRecord>,
        entries: Vec<Entry>,
        lease: Lease,
    },
    Held,
    Ended,
    /// 当前运行已不再等待这次定时唤醒。
    Superseded,
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Outcome {
    Waiting { wake_at: Option<Timestamp> },
    Completed { output: String },
    Failed { error: String },
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Filter {
    pub status: Option<Status>,
    pub workflow: Option<String>,
    pub attributes: BTreeMap<String, String>,
    pub limit: usize,
}

impl Filter {
    pub fn new(limit: usize) -> Self {
        Self {
            status: None,
            workflow: None,
            attributes: BTreeMap::new(),
            limit,
        }
    }

    #[must_use]
    pub fn matches(&self, run: &RunRecord) -> bool {
        self.status.is_none_or(|status| run.status == status)
            && self
                .workflow
                .as_ref()
                .is_none_or(|workflow| run.workflow == *workflow)
            && self
                .attributes
                .iter()
                .all(|(name, value)| run.attributes.get(name) == Some(value))
    }
}
pub(super) fn recovery_page(
    mut runs: Vec<RunRecord>,
    after: Option<RunId>,
    limit: usize,
) -> Vec<RunRecord> {
    runs.retain(|run| after.is_none_or(|id| run.id > id));
    runs.sort_unstable_by_key(|run| run.id);
    runs.dedup_by_key(|run| run.id);
    runs.truncate(limit);
    runs
}

/// 原子领取运行和 token，并通过每次领取的独立租约令牌隔离旧写入。
/// Store 保存原始 JSON 文本，恢复值从 1 开始编号且可重复读取。
pub trait Store: Send + Sync + 'static {
    fn create(&self, run: NewRun) -> impl Future<Output = Result<Created>> + Send;
    fn claim(&self, id: RunId, lease: Duration) -> impl Future<Output = Result<Claim>> + Send;
    /// 自定义存储可覆盖此方法，在领取租约时原子核对唤醒时间。
    fn claim_for(
        &self,
        id: RunId,
        lease: Duration,
        scheduled_for: Option<Timestamp>,
    ) -> impl Future<Output = Result<Claim>> + Send {
        async move {
            if let Some(deadline) = scheduled_for
                && let Some(run) = self.find(id).await?
                && !run.status.has_ended()
                && run.wake_at != Some(deadline)
            {
                return Ok(Claim::Superseded);
            }
            self.claim(id, lease).await
        }
    }
    fn record(
        &self,
        id: RunId,
        lease: &Lease,
        entry: Entry,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn wait(
        &self,
        id: RunId,
        lease: &Lease,
        token: &str,
        number: u32,
    ) -> impl Future<Output = Result<Waited>> + Send;
    fn stop_waiting(
        &self,
        id: RunId,
        lease: &Lease,
        token: &str,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn resume(&self, token: &str, value: String) -> impl Future<Output = Result<Delivery>> + Send;
    fn waiting(&self, token: &str) -> impl Future<Output = Result<Option<RunId>>> + Send;
    fn set_attributes(
        &self,
        id: RunId,
        lease: &Lease,
        attributes: BTreeMap<String, String>,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn renew(
        &self,
        id: RunId,
        lease: &Lease,
        duration: Duration,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn release(
        &self,
        id: RunId,
        lease: &Lease,
        outcome: Outcome,
        now: Timestamp,
    ) -> impl Future<Output = Result<bool>> + Send;
    fn find(&self, id: RunId) -> impl Future<Output = Result<Option<RunRecord>>> + Send;
    fn entries(&self, id: RunId) -> impl Future<Output = Result<Vec<Entry>>> + Send;
    fn list(&self, filter: Filter) -> impl Future<Output = Result<Vec<RunRecord>>> + Send;
    fn cancel(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
    ) -> impl Future<Output = Result<bool>> + Send;
    /// 按当前状态和属性取消。自定义存储应覆盖此方法，在同一临界区内核对条件并取消。
    fn cancel_matching(
        &self,
        id: RunId,
        reason: Option<String>,
        now: Timestamp,
        filter: Filter,
    ) -> impl Future<Output = Result<bool>> + Send {
        async move {
            if !self.find(id).await?.is_some_and(|run| filter.matches(&run)) {
                return Ok(false);
            }
            self.cancel(id, reason, now).await
        }
    }
    fn retry(&self, id: RunId, now: Timestamp) -> impl Future<Output = Result<bool>> + Send;
    fn overdue(&self, now: Timestamp) -> impl Future<Output = Result<Vec<RunRecord>>> + Send;
    /// 按 ID 升序读取游标之后的逾期运行；持久化驱动可将条件和上限下推到存储。
    fn overdue_page(
        &self,
        now: Timestamp,
        after: Option<RunId>,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<RunRecord>>> + Send {
        async move { Ok(recovery_page(self.overdue(now).await?, after, limit)) }
    }
    fn prune(&self, before: Timestamp) -> impl Future<Output = Result<u64>> + Send;
}
