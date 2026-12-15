use super::BatchJob;

use jiff::Timestamp;
use serde::{Serialize, Serializer, ser::SerializeStruct};
use serde_json::{Map, Value};

use crate::{
    queue::{Payload, QueueResult},
    support::facades::Queue,
};

/// A snapshot of the persisted state of a job batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub id: String,
    pub name: String,
    pub total_jobs: u64,
    pub pending_jobs: u64,
    pub failed_jobs: u64,
    pub failed_job_ids: Vec<String>,
    pub options: Map<String, Value>,
    pub cancelled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,
}

impl Batch {
    #[doc(hidden)]
    pub fn new(
        id: crate::queue::BatchId,
        name: Option<String>,
        (total_jobs, pending_jobs, failed_jobs): (u64, u64, u64),
        created_at: Timestamp,
        cancelled_at: Option<Timestamp>,
        finished_at: Option<Timestamp>,
    ) -> Self {
        Self {
            id: id.to_string(),
            name: name.unwrap_or_default(),
            total_jobs,
            pending_jobs,
            failed_jobs,
            failed_job_ids: Vec::new(),
            options: Map::new(),
            created_at,
            cancelled_at,
            finished_at,
        }
    }

    pub(crate) fn tracks_members(&self) -> bool {
        self.options
            .get("member_tracking")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
    pub fn id(&self) -> crate::queue::BatchId {
        self.id.parse().expect("valid persisted batch ID")
    }

    pub fn name(&self) -> Option<&str> {
        (!self.name.is_empty()).then_some(self.name.as_str())
    }

    pub const fn total_jobs(&self) -> u64 {
        self.total_jobs
    }
    pub const fn pending_jobs(&self) -> u64 {
        self.pending_jobs
    }
    pub const fn failed_jobs(&self) -> u64 {
        self.failed_jobs
    }
    pub const fn created_at(&self) -> Timestamp {
        self.created_at
    }
    pub const fn cancelled_at(&self) -> Option<Timestamp> {
        self.cancelled_at
    }
    pub const fn finished_at(&self) -> Option<Timestamp> {
        self.finished_at
    }
    pub fn is_finished(&self) -> bool {
        self.finished()
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled()
    }

    /// Appends jobs to the persisted batch and returns its updated snapshot.
    #[allow(clippy::should_implement_trait, reason = "保留既定公开接口及命名")]
    pub async fn add(&self, jobs: impl IntoIterator<Item = Payload>) -> QueueResult<Option<Self>> {
        let jobs = jobs.into_iter().map(BatchJob::Job).collect();
        Queue::manager()?.append_batch(&self.id, jobs).await
    }

    /// Appends a sequence to the persisted batch.
    pub async fn add_chain(
        &self,
        jobs: impl IntoIterator<Item = Payload>,
    ) -> QueueResult<Option<Self>> {
        let chain = BatchJob::Chain(jobs.into_iter().collect());
        Queue::manager()?.append_batch(&self.id, vec![chain]).await
    }

    pub const fn processed_jobs(&self) -> u64 {
        self.total_jobs.saturating_sub(self.pending_jobs)
    }

    pub const fn progress(&self) -> u8 {
        if self.total_jobs == 0 {
            return 0;
        }
        let total = self.total_jobs as u128;
        let processed = self.processed_jobs() as u128;
        ((100 * processed + total / 2) / total) as u8
    }

    pub fn finished(&self) -> bool {
        self.finished_at.is_some()
    }

    pub fn cancelled(&self) -> bool {
        self.cancelled_at.is_some()
    }

    pub fn canceled(&self) -> bool {
        self.cancelled()
    }

    pub fn has_failures(&self) -> bool {
        self.failed_jobs != 0
    }

    pub fn allows_failures(&self) -> bool {
        self.options
            .get("allowFailures")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
}

impl Serialize for Batch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut batch = serializer.serialize_struct("Batch", 10)?;
        batch.serialize_field("id", &self.id)?;
        batch.serialize_field("name", &self.name())?;
        batch.serialize_field("total_jobs", &self.total_jobs)?;
        batch.serialize_field("pending_jobs", &self.pending_jobs)?;
        batch.serialize_field("failed_jobs", &self.failed_jobs)?;
        batch.serialize_field("processed_jobs", &self.processed_jobs())?;
        batch.serialize_field("progress", &self.progress())?;
        batch.serialize_field("created_at", &self.created_at)?;
        batch.serialize_field("cancelled_at", &self.cancelled_at)?;
        batch.serialize_field("finished_at", &self.finished_at)?;
        batch.end()
    }
}
