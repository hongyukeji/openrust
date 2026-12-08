//! 应用级类型化队列替身。

use std::{
    any::type_name,
    collections::HashSet,
    fmt,
    ops::Deref,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use super::{DispatchOptions, Job, JobId, Payload, QueueFacade, QueueResult};

#[derive(Default)]
pub(super) struct Fakes(Mutex<Vec<Arc<Mutex<Recording>>>>);

#[derive(Default)]
struct Recording {
    only: Option<HashSet<&'static str>>,
    except: HashSet<&'static str>,
    jobs: Vec<Record>,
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

    fn records(&self) -> Vec<Record> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .jobs
            .clone()
    }

    pub fn pushed<J: Job>(&self) -> Vec<Pushed<J>> {
        self.records()
            .into_iter()
            .filter(|record| record.payload.name() == J::NAME)
            .map(|record| Pushed {
                job: decode::<J>(&record.payload),
                id: record.payload.uuid().parse().expect("任务 ID 有效"),
                connection: record.connection,
                queue: record.queue,
                delay: record.delay,
                chain: JobList(
                    record
                        .payload
                        .chain
                        .iter()
                        .flat_map(|chain| chain.remaining.iter().cloned())
                        .collect(),
                ),
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_pushed<J: Job>(&self) -> &Self {
        assert!(self.count::<J>() > 0, "未派发任务 {}", type_name::<J>());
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
        assert!(
            self.pushed::<J>().iter().any(predicate),
            "没有符合条件的任务 {}",
            type_name::<J>()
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
        assert!(self.records().is_empty(), "存在已派发任务");
        self
    }

    #[track_caller]
    pub fn assert_chained<C: JobTypes>(&self) -> &Self {
        let names = C::names();
        let (first, rest) = names.split_first().expect("任务链非空");
        assert!(
            self.records()
                .iter()
                .any(|record| record.payload.name() == *first
                    && record
                        .payload
                        .chain
                        .iter()
                        .flat_map(|chain| chain.remaining.iter().map(Payload::name))
                        .eq(rest.iter().copied())),
            "未派发任务链 {names:?}"
        );
        self
    }

    #[track_caller]
    pub fn assert_pushed_without_chain<J: Job>(&self) -> &Self {
        assert!(
            self.records()
                .iter()
                .any(|record| record.payload.name() == J::NAME
                    && record
                        .payload
                        .chain
                        .as_ref()
                        .is_none_or(|chain| chain.remaining.is_empty())),
            "未派发无后续链的任务 {}",
            type_name::<J>()
        );
        self
    }

    fn count<J: Job>(&self) -> usize {
        self.records()
            .iter()
            .filter(|record| record.payload.name() == J::NAME)
            .count()
    }
}

impl fmt::Debug for QueueFake {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("QueueFake")
            .field(
                "jobs",
                &self
                    .records()
                    .iter()
                    .map(|record| record.payload.name())
                    .collect::<Vec<_>>(),
            )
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
pub struct JobList(Vec<Payload>);

impl JobList {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(Payload::name).collect()
    }
    pub fn get<J: Job>(&self, index: usize) -> Option<Arc<J>> {
        self.0
            .get(index)
            .filter(|payload| payload.name() == J::NAME)
            .map(decode)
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
    pub(super) fn record_fake(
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
        let delay = match options.delay {
            Some(super::Delay::For(duration)) => duration,
            Some(super::Delay::Until(time)) => time
                .duration_since(std::time::SystemTime::now())
                .unwrap_or_default(),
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
