// 源自固定 Laravel Rust Framework v0.1.3，许可证见 LICENSE-UPSTREAM.md。
use super::{Channel, NotifiedBy};
use crate::mail::{Email, Mailable};
use crate::notifications::{ChannelManager, NotificationFacade};
#[cfg(feature = "sms")]
use crate::sms::Sms;
use crate::support::facades::Facade;
use std::any::{Any, type_name};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Clone, PartialEq)]
pub enum Route {
    Mail(Option<crate::mail::Address>),
    #[cfg(feature = "sms")]
    Sms(Option<crate::sms::PhoneNumber>),
    Channel(&'static str, serde_json::Value),
}

#[derive(Default)]
pub(crate) struct Fakes(Mutex<Vec<Arc<Recording>>>);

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
pub fn fake() -> NotificationFake {
    let manager = NotificationFacade::get_facade_root().expect("通知替身需要活动的应用上下文");
    let recording = Arc::new(Recording::default());
    manager
        .typed_fakes
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    NotificationFake { manager, recording }
}

#[must_use = "释放通知替身会恢复原有投递行为"]
pub struct NotificationFake {
    manager: Arc<ChannelManager>,
    recording: Arc<Recording>,
}

impl Drop for NotificationFake {
    fn drop(&mut self) {
        self.manager
            .typed_fakes
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|recording| !Arc::ptr_eq(recording, &self.recording));
    }
}

impl NotificationFake {
    pub fn sent<T: Send + Sync + 'static>(&self) -> Vec<SentNotification<T>> {
        let matching: Vec<(Arc<dyn Any + Send + Sync>, Messages)> = self
            .recording
            .records()
            .iter()
            .filter(|record| record.notification.is::<T>())
            .map(|record| (Arc::clone(&record.notification), record.messages.clone()))
            .collect();

        matching
            .into_iter()
            .filter_map(|(notification, messages)| {
                let notification = notification.downcast::<T>().ok()?;
                Some(SentNotification {
                    notification,
                    messages,
                })
            })
            .collect()
    }

    #[track_caller]
    pub fn assert_sent<T: Send + Sync + 'static>(&self) -> &Self {
        self.assert_sent_where::<T>(|_| true)
    }

    #[track_caller]
    pub fn assert_sent_where<T: Send + Sync + 'static>(
        &self,
        predicate: impl Fn(&SentNotification<T>) -> bool,
    ) -> &Self {
        assert!(
            self.sent::<T>().iter().any(predicate),
            "no matching `{}` was sent; recorded notifications: {:?}",
            type_name::<T>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_sent_to<T: Send + Sync + 'static>(
        &self,
        notifiable: &impl NotifiedBy<T>,
    ) -> &Self {
        self.assert_sent_to_where::<T>(notifiable, |_| true)
    }

    #[track_caller]
    pub fn assert_sent_to_where<T: Send + Sync + 'static>(
        &self,
        notifiable: &impl NotifiedBy<T>,
        predicate: impl Fn(&SentNotification<T>) -> bool,
    ) -> &Self {
        let routes = notifiable.__routes();
        assert!(
            self.sent::<T>()
                .iter()
                .any(|sent| sent.messages.routes == routes && predicate(sent)),
            "no matching `{}` was sent to the notifiable; recorded notifications: {:?}",
            type_name::<T>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_not_sent_to<T: Send + Sync + 'static>(
        &self,
        notifiable: &impl NotifiedBy<T>,
    ) -> &Self {
        let routes = notifiable.__routes();
        assert!(
            !self
                .sent::<T>()
                .iter()
                .any(|sent| sent.messages.routes == routes),
            "a `{}` was sent to the notifiable; recorded notifications: {:?}",
            type_name::<T>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_sent_times<T: Send + Sync + 'static>(&self, expected: usize) -> &Self {
        assert_eq!(
            self.sent::<T>().len(),
            expected,
            "unexpected number of `{}` sent; recorded notifications: {:?}",
            type_name::<T>(),
            self.recorded(),
        );
        self
    }

    #[track_caller]
    pub fn assert_not_sent<T: Send + Sync + 'static>(&self) -> &Self {
        self.assert_sent_times::<T>(0)
    }

    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        let recorded = self.recorded();
        assert!(
            recorded.is_empty(),
            "unexpected notifications were recorded: {recorded:?}"
        );
        self
    }

    fn recorded(&self) -> Vec<String> {
        self.recording
            .records()
            .iter()
            .map(|record| {
                let mode = if record.messages.queued {
                    "queued"
                } else {
                    "sent"
                };
                format!("{} {mode}", record.name)
            })
            .collect()
    }
}

impl fmt::Debug for NotificationFake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NotificationFake")
            .field("recorded", &self.recorded())
            .finish_non_exhaustive()
    }
}

pub struct SentNotification<T> {
    notification: Arc<T>,
    messages: Messages,
}

impl<T> fmt::Debug for SentNotification<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SentNotification")
            .field("type", &type_name::<T>())
            .field("queued", &self.queued())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Default)]
pub struct Messages {
    pub(super) mailer: Option<String>,
    pub(super) mail: Option<(Email, Arc<dyn Any + Send + Sync>)>,
    #[cfg(feature = "sms")]
    pub(super) sms: Option<Sms>,
    pub(super) channels: Vec<ChannelMessage>,
    pub(super) queued: bool,
    pub(super) routes: Vec<Route>,
}

#[derive(Clone)]
pub(super) struct ChannelMessage {
    pub channel: &'static str,
    pub message: Arc<dyn Any + Send + Sync>,
}

impl<T> SentNotification<T> {
    #[must_use]
    pub fn notification(&self) -> &T {
        &self.notification
    }

    #[must_use]
    pub fn mail(&self) -> Option<&Email> {
        self.messages.mail.as_ref().map(|(email, _)| email)
    }

    #[must_use]
    pub fn mailable<M: Mailable + 'static>(&self) -> Option<&M> {
        self.messages
            .mail
            .as_ref()
            .and_then(|(_, mailable)| mailable.downcast_ref())
    }

    #[must_use]
    #[cfg(feature = "sms")]
    pub const fn sms(&self) -> Option<&Sms> {
        self.messages.sms.as_ref()
    }

    #[must_use]
    pub fn message<C: Channel>(&self) -> Option<&C::Message> {
        self.messages
            .channels
            .iter()
            .find(|sent| sent.channel == C::NAME)
            .and_then(|sent| sent.message.downcast_ref())
    }

    #[must_use]
    pub const fn queued(&self) -> bool {
        self.messages.queued
    }
}

impl<T> Clone for SentNotification<T> {
    fn clone(&self) -> Self {
        Self {
            notification: Arc::clone(&self.notification),
            messages: self.messages.clone(),
        }
    }
}

#[derive(Default)]
pub(super) struct Recording(Mutex<Vec<Record>>);

struct Record {
    notification: Arc<dyn Any + Send + Sync>,
    name: &'static str,
    messages: Messages,
}

impl Recording {
    pub(super) fn record<T: Send + Sync + 'static>(
        &self,
        notification: T,
        deliveries: Vec<Messages>,
    ) {
        let notification: Arc<dyn Any + Send + Sync> = Arc::new(notification);
        self.records()
            .extend(deliveries.into_iter().map(|messages| Record {
                notification: notification.clone(),
                name: type_name::<T>(),
                messages,
            }));
    }

    fn records(&self) -> MutexGuard<'_, Vec<Record>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Messages {
    pub(super) fn has_sms(&self) -> bool {
        #[cfg(feature = "sms")]
        {
            self.sms.is_some()
        }
        #[cfg(not(feature = "sms"))]
        {
            false
        }
    }
}
