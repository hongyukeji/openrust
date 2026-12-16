use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use crate::{
    contracts::notifications::{Dispatcher, Factory},
    database::Transaction,
};

use super::{
    Notifiable, Notification, NotificationError, NotificationFake, NotificationFuture,
    NotificationQueueGuard, NotificationResult, NotificationSender,
    channels::{BroadcastChannel, Channel, DatabaseChannel, MailChannel, SlackChannel},
};

type GuardHandler = dyn for<'a> Fn(&'a serde_json::Value) -> NotificationFuture<'a, NotificationResult<bool>>
    + Send
    + Sync;

/// Resolves notification channels and dispatches notifications.
pub struct ChannelManager {
    pub(crate) typed_fakes: crate::notification::Fakes,
    channels: RwLock<HashMap<String, Arc<dyn Channel>>>,
    default_channel: RwLock<String>,
    fake: RwLock<Option<Arc<NotificationFake>>>,
    queue_guards: RwLock<HashMap<String, Arc<GuardHandler>>>,
}

impl Default for ChannelManager {
    fn default() -> Self {
        Self {
            default_channel: RwLock::new("mail".into()),
            typed_fakes: Default::default(),
            fake: RwLock::default(),
            queue_guards: RwLock::default(),
            channels: RwLock::new(
                [
                    ("mail".into(), Arc::new(MailChannel) as Arc<dyn Channel>),
                    (
                        "broadcast".into(),
                        Arc::new(BroadcastChannel) as Arc<dyn Channel>,
                    ),
                    (
                        "database".into(),
                        Arc::new(DatabaseChannel) as Arc<dyn Channel>,
                    ),
                    ("slack".into(), Arc::new(SlackChannel) as Arc<dyn Channel>),
                    #[cfg(feature = "sms")]
                    (
                        "sms".into(),
                        Arc::new(super::channels::SmsChannel::default()) as Arc<dyn Channel>,
                    ),
                ]
                .into(),
            ),
        }
    }
}

impl ChannelManager {
    pub(crate) fn is_faking(&self) -> bool {
        self.active_fake().is_some()
    }

    pub fn fake(&self) -> Arc<NotificationFake> {
        let fake = Arc::new(NotificationFake::default());
        *self.fake.write().expect("notification fake lock poisoned") = Some(fake.clone());
        fake
    }

    pub(super) fn active_fake(&self) -> Option<Arc<NotificationFake>> {
        self.fake
            .read()
            .expect("notification fake lock poisoned")
            .clone()
    }

    /// Registers a delivery decision in applications that dispatch or work notification queues.
    pub fn extend_queue_guard(
        &self,
        name: impl Into<String>,
        handler: impl for<'a> Fn(
            &'a serde_json::Value,
        ) -> NotificationFuture<'a, NotificationResult<bool>>
        + Send
        + Sync
        + 'static,
    ) {
        self.queue_guards
            .write()
            .expect("notification queue guard lock poisoned")
            .insert(name.into(), Arc::new(handler));
    }

    pub(super) async fn allows_queued(
        &self,
        guard: &NotificationQueueGuard,
    ) -> NotificationResult<bool> {
        let handler = self
            .queue_guards
            .read()
            .expect("notification queue guard lock poisoned")
            .get(&guard.name)
            .cloned()
            .ok_or_else(|| super::delivery("Notification queue guard is not registered."))?;
        handler(&guard.data).await
    }

    pub fn extend(&self, name: impl Into<String>, channel: Arc<dyn Channel>) {
        self.channels
            .write()
            .expect("notification channels lock poisoned")
            .insert(name.into(), channel);
    }

    pub fn get_default_driver(&self) -> String {
        self.default_channel
            .read()
            .expect("notification default channel lock poisoned")
            .clone()
    }

    pub fn delivers_via(&self) -> String {
        self.get_default_driver()
    }

    pub fn deliver_via(&self, channel: impl Into<String>) {
        let channel = channel.into();
        *self
            .default_channel
            .write()
            .expect("notification default channel lock poisoned") = channel;
    }

    pub fn channel(&self, name: Option<&str>) -> NotificationResult<Arc<dyn Channel>> {
        self.driver(name)
    }

    pub fn driver(&self, name: Option<&str>) -> NotificationResult<Arc<dyn Channel>> {
        let default;
        let name = match name {
            Some(name) => name,
            None => {
                default = self.get_default_driver();
                &default
            }
        };
        self.channels
            .read()
            .expect("notification channels lock poisoned")
            .get(name)
            .cloned()
            .ok_or_else(|| NotificationError::UnknownChannel { name: name.into() })
    }

    pub async fn send(
        &self,
        recipients: &[&dyn Notifiable],
        notification: &dyn Notification,
    ) -> NotificationResult<()> {
        self.send_in_transaction(recipients, notification, None)
            .await
    }

    pub async fn send_in_transaction(
        &self,
        recipients: &[&dyn Notifiable],
        notification: &dyn Notification,
        transaction: Option<&mut Transaction>,
    ) -> NotificationResult<()> {
        NotificationSender::new(self)
            .send(recipients, notification, transaction)
            .await
    }

    pub async fn send_now(
        &self,
        recipients: &[&dyn Notifiable],
        notification: &dyn Notification,
        channels: Option<&[&str]>,
    ) -> NotificationResult<()> {
        NotificationSender::new(self)
            .send_now(recipients, notification, channels)
            .await
    }
}

impl Factory for ChannelManager {
    fn channel(&self, name: Option<&str>) -> NotificationResult<Arc<dyn Channel>> {
        self.channel(name)
    }
}

impl Dispatcher for ChannelManager {
    fn send<'a>(
        &'a self,
        recipients: &'a [&'a dyn Notifiable],
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<()>> {
        Box::pin(self.send(recipients, notification))
    }

    fn send_now<'a>(
        &'a self,
        recipients: &'a [&'a dyn Notifiable],
        notification: &'a dyn Notification,
        channels: Option<&'a [&'a str]>,
    ) -> NotificationFuture<'a, NotificationResult<()>> {
        Box::pin(self.send_now(recipients, notification, channels))
    }
}
