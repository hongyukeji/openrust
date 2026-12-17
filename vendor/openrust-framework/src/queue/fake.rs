//! 应用级类型化队列替身。

use std::{
    any::type_name,
    collections::{HashMap, HashSet},
    fmt,
    ops::Deref,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use super::{
    Batch, BatchId, Callback, ChainCatchEntry, DispatchOptions, EncodedCallback, Job, JobId,
    Payload, QueueFacade, QueueResult,
};
use crate::bus::{BatchJob, PendingBatch};

#[derive(Default)]
pub(super) struct Fakes(Mutex<Vec<Arc<Mutex<Recording>>>>);

#[derive(Default)]
struct Recording {
    unique: HashMap<(String, String), Option<std::time::SystemTime>>,
    only: Option<HashSet<&'static str>>,
    except: HashSet<&'static str>,
    jobs: Vec<Record>,
    batches: Vec<RecordedBatch>,
}

struct RecordedBatch {
    spec: PushedBatch,
    snapshot: Batch,
}

#[derive(Clone)]
struct Record {
    payload: Payload,
    connection: String,
    queue: String,
    delay: Duration,
}

#[track_caller]
pub fn fake() -> QueueFake {
    let stack = QueueFacade::manager()
        .expect("queue::fake() 需要应用上下文")
        .fakes
        .clone();
    let recording = Arc::new(Mutex::new(Recording::default()));
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    QueueFake { stack, recording }
}

#[must_use = "持有队列替身直到测试操作结束"]
pub struct QueueFake {
    stack: Arc<Fakes>,
    recording: Arc<Mutex<Recording>>,
}

impl Drop for QueueFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl QueueFake {
    pub fn only<J: Job>(self) -> Self {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .only
            .get_or_insert_with(HashSet::new)
            .insert(J::NAME);
        self
    }

    pub fn except<J: Job>(self) -> Self {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .except
            .insert(J::NAME);
        self
    }

    fn recorded_names(&self) -> Vec<String> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .jobs
            .iter()
            .map(|record| record.payload.name().to_owned())
            .collect()
    }

    pub fn pushed<J: Job>(&self) -> Vec<Pushed<J>> {
        // 只复制目标类型的记录，并在释放锁后解码用户任务。
        let records: Vec<_> = self
            .recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .jobs
            .iter()
            .filter(|record| record.payload.name() == J::NAME)
            .cloned()
            .collect();
        records
            .into_iter()
            .map(|record| Pushed {
                job: decode::<J>(&record.payload),
                id: record.payload.uuid().parse().expect("任务 ID 有效"),
                connection: record.connection,
                queue: record.queue,
                delay: record.delay,
                chain: JobList::with_routing(
                    record
                        .payload
                        .chain
                        .iter()
                        .flat_map(|chain| chain.remaining.iter().cloned()),
                    record
                        .payload
                        .chain_route
                        .as_deref()
                        .and_then(|route| route.connection.as_deref()),
                    record
                        .payload
                        .chain_route
                        .as_deref()
                        .and_then(|route| route.queue.as_deref()),
                ),
                catch: CallbackList(
                    record
                        .payload
                        .chain_catches()
                        .iter()
                        .filter_map(|entry| match entry {
                            ChainCatchEntry::Typed(callback) => Some(callback.clone()),
                            ChainCatchEntry::Named(_) => None,
                        })
                        .collect(),
                ),
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_pushed<J: Job>(&self) -> &Self {
        assert!(
            self.count::<J>() > 0,
            "未派发任务 {}，实际记录：{:?}",
            type_name::<J>(),
            self.recorded_names()
        );
        self
    }

    #[track_caller]
    pub fn assert_pushed_times<J: Job>(&self, expected: usize) -> &Self {
        assert_eq!(
            self.count::<J>(),
            expected,
            "任务 {} 派发次数不符",
            type_name::<J>()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_pushed<J: Job>(&self) -> &Self {
        self.assert_pushed_times::<J>(0)
    }

    #[track_caller]
    pub fn assert_pushed_where<J: Job>(&self, predicate: impl Fn(&Pushed<J>) -> bool) -> &Self {
        let jobs = self.pushed::<J>();
        assert!(
            jobs.iter().any(predicate),
            "没有符合条件的任务 {}，该类型共记录 {} 次",
            type_name::<J>(),
            jobs.len()
        );
        self
    }

    #[track_caller]
    pub fn assert_not_pushed_where<J: Job>(&self, predicate: impl Fn(&Pushed<J>) -> bool) -> &Self {
        assert!(
            !self.pushed::<J>().iter().any(predicate),
            "存在符合条件的任务 {}",
            type_name::<J>()
        );
        self
    }

    #[track_caller]
    pub fn assert_nothing_pushed(&self) -> &Self {
        let names = self.recorded_names();
        assert!(names.is_empty(), "存在已派发任务：{names:?}");
        self
    }

    #[track_caller]
    pub fn assert_chained<C: JobTypes>(&self) -> &Self {
        let names = C::names();
        let (first, rest) = names.split_first().expect("任务链非空");
        let chains = self.chains(first);
        assert!(
            chains.iter().any(|chain| chain == rest),
            "未派发任务链 {names:?}，任务 {first} 的实际后续链：{chains:?}"
        );
        self
    }

    #[track_caller]
    pub fn assert_pushed_without_chain<J: Job>(&self) -> &Self {
        let chains = self.chains(J::NAME);
        assert!(
            chains.iter().any(Vec::is_empty),
            "未派发无后续链的任务 {}，实际后续链：{chains:?}",
            type_name::<J>()
        );
        self
    }

    fn chains(&self, first: &str) -> Vec<Vec<String>> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .jobs
            .iter()
            .filter(|record| record.payload.name() == first)
            .map(|record| {
                record
                    .payload
                    .chain
                    .iter()
                    .flat_map(|chain| &chain.remaining)
                    .map(|payload| link_name(payload).to_owned())
                    .collect()
            })
            .collect()
    }

    fn count<J: Job>(&self) -> usize {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .jobs
            .iter()
            .filter(|record| record.payload.name() == J::NAME)
            .count()
    }

    pub fn batches(&self) -> Vec<PushedBatch> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .batches
            .iter()
            .map(|batch| batch.spec.clone())
            .collect()
    }

    #[track_caller]
    pub fn assert_batched(&self, predicate: impl Fn(&PushedBatch) -> bool) -> &Self {
        assert!(
            self.batches().iter().any(predicate),
            "没有符合条件的已派发批次"
        );
        self
    }

    #[track_caller]
    pub fn assert_batch_count(&self, expected: usize) -> &Self {
        assert_eq!(self.batches().len(), expected, "批次派发次数不符");
        self
    }

    #[track_caller]
    pub fn assert_nothing_batched(&self) -> &Self {
        self.assert_batch_count(0)
    }
}

impl fmt::Debug for QueueFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("QueueFake")
            .field("jobs", &self.recorded_names())
            .finish()
    }
}

fn decode<J: Job>(payload: &Payload) -> Arc<J> {
    let rows = payload.dispatched_rows.as_ref().expect("任务缺少派发快照");
    Arc::new(
        J::__assemble(payload.data().clone(), rows)
            .unwrap_or_else(|error| panic!("任务 {} 恢复失败：{error}", J::NAME)),
    )
}

#[derive(Debug, Clone, Default)]
pub struct JobList(pub(super) Vec<Payload>);

fn link_name(payload: &Payload) -> &str {
    if payload.chained_batch.is_some() {
        "batch"
    } else {
        payload.name()
    }
}

fn inherit_batch_routing(
    mut payload: Payload,
    connection: Option<&str>,
    queue: Option<&str>,
) -> Payload {
    if let Some(batch) = payload.chained_batch.as_mut() {
        crate::bus::ChainedBatch::inherit_routing(&mut batch.pending.options, connection, queue);
    }
    payload
}

impl JobList {
    fn with_routing(
        jobs: impl IntoIterator<Item = Payload>,
        connection: Option<&str>,
        queue: Option<&str>,
    ) -> Self {
        Self(
            jobs.into_iter()
                .map(|payload| inherit_batch_routing(payload, connection, queue))
                .collect(),
        )
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(link_name).collect()
    }
    pub fn get<J: Job>(&self, index: usize) -> Option<Arc<J>> {
        self.0
            .get(index)
            .filter(|payload| payload.chained_batch.is_none() && payload.name() == J::NAME)
            .map(decode)
    }

    pub fn batch(&self, index: usize) -> Option<PushedBatch> {
        let spec = self.0.get(index)?.chained_batch.as_ref()?;
        Some(PushedBatch {
            id: spec.id?,
            spec: spec.pending.clone(),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct CallbackList(Vec<EncodedCallback>);

impl CallbackList {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(EncodedCallback::name).collect()
    }
    pub fn get<C: Callback>(&self, index: usize) -> Option<Arc<C>> {
        self.0
            .get(index)
            .filter(|callback| callback.name() == C::NAME)
            .map(EncodedCallback::decode_dispatched::<C>)
    }
}

#[derive(Debug, Clone)]
pub struct PushedBatch {
    id: BatchId,
    spec: PendingBatch,
}

impl PushedBatch {
    pub const fn id(&self) -> BatchId {
        self.id
    }
    pub fn name(&self) -> Option<&str> {
        (!self.spec.name.is_empty()).then_some(self.spec.name.as_str())
    }
    pub fn jobs(&self) -> JobList {
        JobList(
            self.spec
                .jobs
                .iter()
                .filter_map(|job| match job {
                    BatchJob::Job(payload) => Some(payload.clone()),
                    BatchJob::Chain(chain) => chain.front().cloned(),
                    BatchJob::TypedChain(chain) => chain.jobs.front().cloned().map(|payload| {
                        let (connection, queue) = self.chain_routing(chain);
                        inherit_batch_routing(payload, connection, queue)
                    }),
                })
                .collect(),
        )
    }
    pub fn chain(&self, index: usize) -> JobList {
        match self.spec.jobs.get(index) {
            Some(BatchJob::Chain(chain)) => JobList(chain.iter().skip(1).cloned().collect()),
            Some(BatchJob::TypedChain(chain)) => {
                let (connection, queue) = self.chain_routing(chain);
                JobList::with_routing(chain.jobs.iter().skip(1).cloned(), connection, queue)
            }
            _ => JobList::default(),
        }
    }
    fn chain_routing<'a>(
        &'a self,
        chain: &'a crate::bus::BatchChain,
    ) -> (Option<&'a str>, Option<&'a str>) {
        (
            self.connection().or(chain.connection.as_deref()),
            self.queue().or(chain.queue.as_deref()),
        )
    }
    fn callbacks(&self, phase: &str) -> CallbackList {
        CallbackList(
            self.spec
                .dispatched_callbacks
                .get(phase)
                .cloned()
                .unwrap_or_default(),
        )
    }
    pub fn then(&self) -> CallbackList {
        self.callbacks("then")
    }
    pub fn catch(&self) -> CallbackList {
        self.callbacks("catch")
    }
    pub fn finally(&self) -> CallbackList {
        self.callbacks("finally")
    }
    pub fn allows_failures(&self) -> bool {
        self.spec
            .options
            .get("allowFailures")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    }
    pub fn connection(&self) -> Option<&str> {
        self.spec
            .options
            .get("connection")
            .and_then(serde_json::Value::as_str)
    }
    pub fn queue(&self) -> Option<&str> {
        self.spec
            .options
            .get("queue")
            .and_then(serde_json::Value::as_str)
    }
}

#[derive(Debug)]
pub struct Pushed<J> {
    job: Arc<J>,
    id: JobId,
    connection: String,
    queue: String,
    delay: Duration,
    chain: JobList,
    catch: CallbackList,
}

impl<J> Clone for Pushed<J> {
    fn clone(&self) -> Self {
        Self {
            job: self.job.clone(),
            id: self.id,
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            delay: self.delay,
            chain: self.chain.clone(),
            catch: self.catch.clone(),
        }
    }
}

impl<J> Deref for Pushed<J> {
    type Target = J;
    fn deref(&self) -> &J {
        &self.job
    }
}

impl<J> Pushed<J> {
    pub fn job(&self) -> &J {
        &self.job
    }
    pub const fn id(&self) -> JobId {
        self.id
    }
    pub fn connection(&self) -> &str {
        &self.connection
    }
    pub fn queue(&self) -> &str {
        &self.queue
    }
    pub fn delay(&self) -> crate::time::ExactDuration {
        self.delay.into()
    }
    pub const fn chain(&self) -> &JobList {
        &self.chain
    }
    pub const fn chain_catch(&self) -> &CallbackList {
        &self.catch
    }
}

pub trait JobTypes {
    #[doc(hidden)]
    fn names() -> Vec<&'static str>;
}
impl<J: Job> JobTypes for J {
    fn names() -> Vec<&'static str> {
        vec![J::NAME]
    }
}
macro_rules! job_types {
    ($($name:ident),+) => { impl<$($name: Job),+> JobTypes for ($($name,)+) { fn names() -> Vec<&'static str> { vec![$($name::NAME),+] } } };
}
job_types!(A);
job_types!(A, B);
job_types!(A, B, C);
job_types!(A, B, C, D);
job_types!(A, B, C, D, E);
job_types!(A, B, C, D, E, F);
job_types!(A, B, C, D, E, F, G);
job_types!(A, B, C, D, E, F, G, H);

impl super::QueueManager {
    pub(super) fn record_fake_batch(
        &self,
        id: BatchId,
        spec: &PendingBatch,
    ) -> QueueResult<Option<Batch>> {
        let Some(recording) = self
            .fakes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
        else {
            return Ok(None);
        };
        let count = spec
            .jobs
            .iter()
            .map(|job| match job {
                BatchJob::Job(_) => 1,
                BatchJob::Chain(chain) => chain.len(),
                BatchJob::TypedChain(chain) => chain.jobs.len(),
            })
            .try_fold(0_u64, |total, size| {
                total.checked_add(u64::try_from(size).ok()?)
            })
            .ok_or(super::QueueError::InvalidPayload)?;
        let mut snapshot = Batch::new(
            id,
            Some(spec.name.clone()),
            (count, count, 0),
            crate::time::clock_timestamp(),
            None,
            None,
        );
        snapshot.options = spec.options.clone();
        snapshot
            .options
            .insert("member_tracking".into(), true.into());
        recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .batches
            .push(RecordedBatch {
                spec: PushedBatch {
                    id,
                    spec: spec.clone(),
                },
                snapshot: snapshot.clone(),
            });
        Ok(Some(snapshot))
    }

    pub(crate) fn find_fake_batch(&self, id: &str) -> Option<Batch> {
        let stack = self.fakes.0.lock().unwrap_or_else(PoisonError::into_inner);
        stack.iter().rev().find_map(|recording| {
            recording
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .batches
                .iter()
                .find(|batch| batch.snapshot.id == id)
                .map(|batch| batch.snapshot.clone())
        })
    }

    pub(crate) fn cancel_fake_batch(&self, id: &str) -> Option<Batch> {
        let stack = self.fakes.0.lock().unwrap_or_else(PoisonError::into_inner);
        stack.iter().rev().find_map(|recording| {
            let mut recording = recording.lock().unwrap_or_else(PoisonError::into_inner);
            let batch = recording
                .batches
                .iter_mut()
                .find(|batch| batch.snapshot.id == id)?;
            batch
                .snapshot
                .cancelled_at
                .get_or_insert_with(crate::time::clock_timestamp);
            Some(batch.snapshot.clone())
        })
    }

    pub(crate) fn record_fake(
        &self,
        payload: &Payload,
        options: &DispatchOptions,
    ) -> QueueResult<bool> {
        let Some(recording) = self
            .fakes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
        else {
            return Ok(false);
        };
        let mut state = recording.lock().unwrap_or_else(PoisonError::into_inner);
        if state.except.contains(payload.name())
            || state
                .only
                .as_ref()
                .is_some_and(|only| !only.contains(payload.name()))
        {
            return Ok(false);
        }
        let (connection, queue) = self.route_chain_step(options)?;
        if let (Some(id), Some(ttl)) = (&payload.unique_id, payload.options().unique_for) {
            let now = crate::time::as_system_time(crate::time::clock_timestamp());
            let key = (payload.name().to_owned(), id.clone());
            if state
                .unique
                .get(&key)
                .is_some_and(|expires| expires.is_none_or(|at| at > now))
            {
                return Ok(true);
            }
            state.unique.insert(key, now.checked_add(ttl));
        }
        let delay = match options.delay {
            Some(delay) => delay.remaining(),
            None => payload.options().debounce_for.unwrap_or_default(),
        };
        state.jobs.push(Record {
            payload: payload.clone(),
            connection,
            queue,
            delay,
        });
        Ok(true)
    }
}
