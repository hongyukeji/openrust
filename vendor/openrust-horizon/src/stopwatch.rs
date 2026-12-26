use openrust::{
    contracts::events::{Event, Listener},
    events::{EventContext, EventFuture, EventResult, ListenerResponse},
    queue::events::{JobExceptionOccurred, JobFailed, JobSnapshot},
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::time::Instant;

use crate::JobReserved;

/// 应用内任务计时器，读数的单位为毫秒。
#[derive(Default)]
pub struct Stopwatch {
    timers: Mutex<HashMap<String, Timer>>,
}

#[derive(Clone, Copy)]
struct Timer {
    started: Instant,
    attempt: Option<u32>,
}

impl Stopwatch {
    pub fn start(&self, key: &str) {
        self.timers().insert(
            key.into(),
            Timer {
                started: Instant::now(),
                attempt: None,
            },
        );
    }

    pub fn check(&self, key: &str) -> Option<f64> {
        let timer = self.timers().get(key).copied()?;
        Some(round_milliseconds(timer.started.elapsed()))
    }

    pub fn forget(&self, key: &str) {
        self.timers().remove(key);
    }

    pub(crate) fn start_attempt(&self, key: &str, attempt: u32) {
        let mut timers = self.timers();
        if timers
            .get(key)
            .and_then(|timer| timer.attempt)
            .is_none_or(|active| active <= attempt)
        {
            timers.insert(
                key.into(),
                Timer {
                    started: Instant::now(),
                    attempt: Some(attempt),
                },
            );
        }
    }

    pub(crate) fn check_attempt(&self, key: &str, attempt: u32) -> Option<f64> {
        let timer = self.timers().get(key).copied()?;
        timer
            .matches(attempt)
            .then(|| round_milliseconds(timer.started.elapsed()))
    }

    pub(crate) fn forget_attempt(&self, key: &str, attempt: u32) {
        let mut timers = self.timers();
        if timers.get(key).is_some_and(|timer| timer.matches(attempt)) {
            timers.remove(key);
        }
    }

    fn timers(&self) -> MutexGuard<'_, HashMap<String, Timer>> {
        self.timers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Timer {
    fn matches(self, attempt: u32) -> bool {
        self.attempt.is_none_or(|active| active == attempt)
    }
}

/// 在保留事件中开始计时，计时器按投递 ID 和尝试次数维护。
pub struct StartTimingJob(Arc<Stopwatch>);

impl StartTimingJob {
    pub const fn new(watch: Arc<Stopwatch>) -> Self {
        Self(watch)
    }

    pub(crate) fn record(watch: &Stopwatch, event: &JobReserved) {
        watch.start_attempt(&event.job.id, event.job.attempts);
    }
}

impl Listener for StartTimingJob {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobReserved>() {
                Self::record(&self.0, event);
            }
            Ok(None)
        })
    }
}

/// 队列报告异常或失败时移除对应尝试的计时器。
pub struct ForgetJobTimer(Arc<Stopwatch>);

impl ForgetJobTimer {
    pub const fn new(watch: Arc<Stopwatch>) -> Self {
        Self(watch)
    }

    pub(crate) fn record(watch: &Stopwatch, job: &JobSnapshot) {
        watch.forget_attempt(&job.id, job.attempts);
    }
}

impl Listener for ForgetJobTimer {
    fn handle<'a>(
        &'a self,
        event: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            if let Some(event) = event.downcast_ref::<JobExceptionOccurred>() {
                Self::record(&self.0, &event.job);
            } else if let Some(event) = event.downcast_ref::<JobFailed>() {
                Self::record(&self.0, &event.job);
            }
            Ok(None)
        })
    }
}

pub(crate) fn round_milliseconds(duration: Duration) -> f64 {
    ((duration.as_nanos() + 5_000) / 10_000) as f64 / 100.
}
