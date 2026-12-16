use std::{
    ops::Deref,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use super::{Sms, SmsFacade};
use openrust::{support::facades::Facade, time::ExactDuration};

#[derive(Default)]
pub(crate) struct Fakes(Mutex<Vec<Arc<Recording>>>);

impl Fakes {
    pub(crate) fn active(&self) -> Option<Arc<Recording>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

#[derive(Default)]
pub(crate) struct Recording(Mutex<Vec<Delivery>>);

#[derive(Clone)]
enum Delivery {
    Sent(Sms),
    Queued(QueuedSms),
}

impl Recording {
    pub(crate) fn sent(&self, sms: Sms) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Delivery::Sent(sms));
    }

    pub(crate) fn queued(&self, sms: Sms, connection: String, queue: String, delay: Duration) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Delivery::Queued(QueuedSms {
                sms,
                connection,
                queue,
                delay,
            }));
    }
}

/// 在当前应用内记录短信发送和队列派发。
#[track_caller]
pub fn fake() -> SmsFake {
    let stack = SmsFacade::get_facade_root()
        .expect("sms::fake() 需要应用上下文")
        .native_fakes
        .clone();
    let recording = Arc::new(Recording::default());
    stack
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    SmsFake { stack, recording }
}

#[must_use = "持有短信替身直到测试操作结束"]
pub struct SmsFake {
    stack: Arc<Fakes>,
    recording: Arc<Recording>,
}

impl Drop for SmsFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl SmsFake {
    pub fn sent(&self) -> Vec<Sms> {
        self.recording
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|delivery| match delivery {
                Delivery::Sent(sms) => Some(sms.clone()),
                Delivery::Queued(_) => None,
            })
            .collect()
    }

    pub fn queued(&self) -> Vec<QueuedSms> {
        self.recording
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|delivery| match delivery {
                Delivery::Queued(sms) => Some(sms.clone()),
                Delivery::Sent(_) => None,
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_sent_where(&self, predicate: impl Fn(&Sms) -> bool) -> &Self {
        assert!(
            self.sent().iter().any(predicate),
            "未找到符合条件的已发送短信"
        );
        self
    }

    #[track_caller]
    pub fn assert_sent_times(&self, expected: usize) -> &Self {
        assert_eq!(self.sent().len(), expected, "已发送短信数量不符");
        self
    }

    #[track_caller]
    pub fn assert_queued_where(&self, predicate: impl Fn(&QueuedSms) -> bool) -> &Self {
        assert!(
            self.queued().iter().any(predicate),
            "未找到符合条件的已派发短信"
        );
        self
    }

    #[track_caller]
    pub fn assert_queued_times(&self, expected: usize) -> &Self {
        assert_eq!(self.queued().len(), expected, "已派发短信数量不符");
        self
    }

    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        self.assert_sent_times(0).assert_queued_times(0)
    }
}

#[derive(Clone, Debug)]
pub struct QueuedSms {
    sms: Sms,
    connection: String,
    queue: String,
    delay: Duration,
}

impl QueuedSms {
    pub fn connection(&self) -> &str {
        &self.connection
    }
    pub fn queue(&self) -> &str {
        &self.queue
    }
    pub fn delay(&self) -> ExactDuration {
        self.delay.into()
    }
}

impl Deref for QueuedSms {
    type Target = Sms;
    fn deref(&self) -> &Sms {
        &self.sms
    }
}
