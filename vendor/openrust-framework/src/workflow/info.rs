//! 工作流运行与步骤的公开快照。
// 源自固定上游，许可证见 LICENSE-UPSTREAM.md。
use std::collections::BTreeMap;

use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::store::{Entry, EntryStatus, Kind, RunRecord};
use super::{RunId, Status};
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunInfo {
    id: RunId,
    workflow: String,
    status: Status,
    #[serde(serialize_with = "as_json")]
    output: Option<String>,
    error: Option<String>,
    wake_at: Option<Timestamp>,
    created_at: Timestamp,
    finished_at: Option<Timestamp>,
    attributes: BTreeMap<String, String>,
    purged: bool,
    steps: Vec<StepInfo>,
}

impl RunInfo {
    pub(super) fn new(run: RunRecord, entries: Vec<Entry>) -> Self {
        Self {
            id: run.id,
            workflow: run.workflow,
            status: run.status,
            output: run.output,
            error: run.error,
            wake_at: run.wake_at,
            created_at: run.created_at,
            finished_at: run.finished_at,
            purged: run.purge && run.status.has_ended(),
            attributes: run.attributes,
            steps: entries.into_iter().map(StepInfo::new).collect(),
        }
    }
    #[must_use]
    pub const fn id(&self) -> RunId {
        self.id
    }
    #[must_use]
    pub fn workflow(&self) -> &str {
        &self.workflow
    }
    #[must_use]
    pub const fn status(&self) -> Status {
        self.status
    }
    #[must_use]
    pub fn steps(&self) -> &[StepInfo] {
        &self.steps
    }
    pub fn output<T: DeserializeOwned>(&self) -> crate::Result<Option<T>> {
        self.output
            .as_deref()
            .map(|output| serde_json::from_str(output))
            .transpose()
            .map_err(Into::into)
    }
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    #[must_use]
    pub const fn attributes(&self) -> &BTreeMap<String, String> {
        &self.attributes
    }
    #[must_use]
    pub const fn purged(&self) -> bool {
        self.purged
    }
    #[must_use]
    pub const fn wake_at(&self) -> Option<Timestamp> {
        self.wake_at
    }
    #[must_use]
    pub const fn created_at(&self) -> Timestamp {
        self.created_at
    }
    #[must_use]
    pub const fn finished_at(&self) -> Option<Timestamp> {
        self.finished_at
    }
    pub fn waiting_for(&self) -> impl Iterator<Item = &str> {
        self.steps
            .iter()
            .filter(|step| step.status == EntryStatus::Pending)
            .filter_map(|step| match step.kind {
                Kind::Wait => Some(step.name.as_str()),
                Kind::Inbox => step.name.rsplit_once(" #").map(|(token, _)| token),
                _ => None,
            })
    }
}
fn as_json<S: serde::Serializer>(
    output: &Option<String>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let value = output
        .as_deref()
        .map(serde_json::from_str::<serde_json::Value>)
        .transpose()
        .map_err(serde::ser::Error::custom)?;

    value.serialize(serializer)
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepInfo {
    kind: Kind,
    name: String,
    status: EntryStatus,
    tries: u32,
    error: Option<String>,
    wake_at: Option<Timestamp>,
    started_at: Timestamp,
    finished_at: Option<Timestamp>,
    timed_out: bool,
}

impl StepInfo {
    fn new(entry: Entry) -> Self {
        Self {
            timed_out: matches!(entry.kind, Kind::Wait | Kind::Inbox)
                && entry.status == EntryStatus::Completed
                && entry.output.is_none(),
            kind: entry.kind,
            name: entry.name,
            status: entry.status,
            tries: entry.tries,
            error: entry.error,
            wake_at: entry.wake_at,
            started_at: entry.started_at,
            finished_at: entry.finished_at,
        }
    }
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.kind
    }
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
    #[must_use]
    pub const fn status(&self) -> EntryStatus {
        self.status
    }
    #[must_use]
    pub const fn tries(&self) -> u32 {
        self.tries
    }
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    #[must_use]
    pub const fn wake_at(&self) -> Option<Timestamp> {
        self.wake_at
    }
    #[must_use]
    pub const fn started_at(&self) -> Timestamp {
        self.started_at
    }
    #[must_use]
    pub const fn finished_at(&self) -> Option<Timestamp> {
        self.finished_at
    }
    #[must_use]
    pub const fn timed_out(&self) -> bool {
        self.timed_out
    }
}
