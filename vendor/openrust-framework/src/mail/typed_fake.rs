// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use std::any::{Any, type_name};
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{Email, MailManager, Mailable};
use crate::{support::facades::Facade, time::ExactDuration};

#[derive(Default)]
pub(super) struct Fakes(Mutex<Vec<Arc<Recording>>>);

impl Fakes {
    pub(super) fn active(&self) -> Option<Arc<Recording>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

#[track_caller]
pub fn fake() -> TypedMailFake {
    let manager = super::Mail::get_facade_root().expect("邮件替身需要活动的应用上下文");
    let recording = Arc::new(Recording::default());
    manager
        .typed_fakes
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    TypedMailFake { manager, recording }
}

#[must_use = "释放邮件替身会恢复原有投递行为"]
pub struct TypedMailFake {
    manager: Arc<MailManager>,
    recording: Arc<Recording>,
}

impl Drop for TypedMailFake {
    fn drop(&mut self) {
        self.manager
            .typed_fakes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl TypedMailFake {
    pub fn sent<M: Mailable + 'static>(&self) -> Vec<SentEmail<M>> {
        self.records::<M>()
            .filter_map(|(mailable, email, delivery)| match delivery {
                Delivery::Sent => Some(SentEmail { mailable, email }),
                Delivery::Queued { .. } => None,
            })
            .collect()
    }

    pub fn queued<M: Mailable + 'static>(&self) -> Vec<QueuedEmail<M>> {
        self.records::<M>()
            .filter_map(|(mailable, email, delivery)| match delivery {
                Delivery::Queued {
                    connection,
                    queue,
                    delay,
                } => Some(QueuedEmail {
                    mailable,
                    email,
                    connection,
                    queue,
                    delay,
                }),
                Delivery::Sent => None,
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_sent<M: Mailable + 'static>(&self) -> &Self {
        self.assert_sent_where::<M>(|_| true)
    }

    #[track_caller]
    pub fn assert_sent_where<M: Mailable + 'static>(
        &self,
        predicate: impl Fn(&SentEmail<M>) -> bool,
    ) -> &Self {
        assert!(
            self.sent::<M>().iter().any(predicate),
            "没有发送匹配的 `{}`，邮件记录： {:?}",
            type_name::<M>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_sent_times<M: Mailable + 'static>(&self, expected: usize) -> &Self {
        self.assert_times::<M>("sent", self.sent::<M>().len(), expected)
    }

    #[track_caller]
    pub fn assert_queued<M: Mailable + 'static>(&self) -> &Self {
        self.assert_queued_where::<M>(|_| true)
    }

    #[track_caller]
    pub fn assert_queued_where<M: Mailable + 'static>(
        &self,
        predicate: impl Fn(&QueuedEmail<M>) -> bool,
    ) -> &Self {
        assert!(
            self.queued::<M>().iter().any(predicate),
            "没有排队匹配的 `{}`，邮件记录： {:?}",
            type_name::<M>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_queued_times<M: Mailable + 'static>(&self, expected: usize) -> &Self {
        self.assert_times::<M>("queued", self.queued::<M>().len(), expected)
    }

    #[track_caller]
    pub fn assert_not_sent<M: Mailable + 'static>(&self) -> &Self {
        self.assert_sent_times::<M>(0).assert_queued_times::<M>(0)
    }

    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        let recorded = self.recorded();
        assert!(recorded.is_empty(), "存在意外的邮件记录： {recorded:?}");
        self
    }

    fn records<M: Mailable + 'static>(&self) -> std::vec::IntoIter<(Arc<M>, Email, Delivery)> {
        let matching: Vec<(Arc<M>, Email, Delivery)> = self
            .recording
            .records()
            .iter()
            .filter_map(|record| {
                let mailable = Arc::clone(&record.mailable.value).downcast::<M>().ok()?;
                Some((mailable, record.email.clone(), record.delivery.clone()))
            })
            .collect();

        matching.into_iter()
    }

    #[track_caller]
    fn assert_times<M: Mailable + 'static>(
        &self,
        delivery: &str,
        actual: usize,
        expected: usize,
    ) -> &Self {
        assert_eq!(
            actual,
            expected,
            "`{}` {delivery} 数量不符，邮件记录： {:?}",
            type_name::<M>(),
            self.recorded(),
        );
        self
    }

    fn recorded(&self) -> Vec<String> {
        self.recording
            .records()
            .iter()
            .map(|record| {
                let delivery = match record.delivery {
                    Delivery::Sent => "sent",
                    Delivery::Queued { .. } => "queued",
                };
                let to: Vec<String> = record.email.to().iter().map(ToString::to_string).collect();
                format!(
                    "{} {delivery} via `{}` to [{}]: {:?}",
                    record.mailable.name,
                    record.mailer,
                    to.join(", "),
                    record.email.subject(),
                )
            })
            .collect()
    }
}

impl fmt::Debug for TypedMailFake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypedMailFake")
            .field("recorded", &self.recorded())
            .finish_non_exhaustive()
    }
}

pub struct SentEmail<M> {
    mailable: Arc<M>,
    email: Email,
}

impl<M> SentEmail<M> {
    #[must_use]
    pub fn mailable(&self) -> &M {
        &self.mailable
    }
}

impl<M> Clone for SentEmail<M> {
    fn clone(&self) -> Self {
        Self {
            mailable: Arc::clone(&self.mailable),
            email: self.email.clone(),
        }
    }
}

impl<M> Deref for SentEmail<M> {
    type Target = Email;

    fn deref(&self) -> &Email {
        &self.email
    }
}

pub struct QueuedEmail<M> {
    mailable: Arc<M>,
    email: Email,
    connection: String,
    queue: String,
    delay: Duration,
}

impl<M> QueuedEmail<M> {
    #[must_use]
    pub fn mailable(&self) -> &M {
        &self.mailable
    }

    #[must_use]
    pub fn connection(&self) -> &str {
        &self.connection
    }

    #[must_use]
    pub fn queue(&self) -> &str {
        &self.queue
    }

    #[must_use]
    pub fn delay(&self) -> ExactDuration {
        self.delay.into()
    }
}

impl<M> Clone for QueuedEmail<M> {
    fn clone(&self) -> Self {
        Self {
            mailable: Arc::clone(&self.mailable),
            email: self.email.clone(),
            connection: self.connection.clone(),
            queue: self.queue.clone(),
            delay: self.delay,
        }
    }
}

impl<M> Deref for QueuedEmail<M> {
    type Target = Email;

    fn deref(&self) -> &Email {
        &self.email
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Delivery {
    Sent,
    Queued {
        connection: String,
        queue: String,
        delay: Duration,
    },
}

#[derive(Default)]
pub(crate) struct Recording(Mutex<Vec<Record>>);

struct Record {
    mailable: Built,
    mailer: String,
    email: Email,
    delivery: Delivery,
}

#[derive(Clone)]
pub(crate) struct Built {
    value: Arc<dyn Any + Send + Sync>,
    name: &'static str,
}

impl Built {
    pub(crate) fn new<M: Mailable + 'static>(mailable: M) -> Self {
        Self {
            value: Arc::new(mailable),
            name: type_name::<M>(),
        }
    }
}

impl Recording {
    pub(super) fn sent<M: Mailable + 'static>(
        &self,
        mailable: M,
        mailer: String,
        draft: super::MessageDraft,
    ) -> crate::Result<()> {
        self.record(
            Built::new(mailable),
            mailer,
            Email::render(draft)?,
            Delivery::Sent,
        );
        Ok(())
    }

    pub(super) fn record(&self, mailable: Built, mailer: String, email: Email, delivery: Delivery) {
        let record = Record {
            mailable,
            mailer,
            email,
            delivery,
        };
        self.records().push(record);
    }

    fn records(&self) -> MutexGuard<'_, Vec<Record>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
