use std::sync::Arc;

use crate::{
    container::ServiceKey,
    contracts::{
        container::Container as _,
        notifications::{Dispatcher, Factory},
    },
    events::Dispatcher as EventDispatcher,
    foundation::Application,
    http::HttpFuture,
    queue::QueueManager,
    support::{ProviderResult, ServiceProvider},
};

use super::{ChannelManager, SendQueuedNotifications, channels::BroadcastNotificationCreated};

/// Registers the notification channel manager and queued delivery handler.
pub struct NotificationServiceProvider;

impl ServiceProvider for NotificationServiceProvider {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            container
                .singleton_named("notifications", |_| Ok(Arc::new(ChannelManager::default())))?;
            #[cfg(feature = "sms")]
            container.singleton::<super::sms::SmsManager, _>(|container| {
                Ok(Arc::new(super::sms::SmsManager::new(
                    container.get::<dyn crate::contracts::config::Repository>("config")?,
                )))
            })?;
            container.alias("notifications", ServiceKey::typed::<ChannelManager>())?;
            container
                .singleton::<dyn Factory, _>(|container| Ok(container.make::<ChannelManager>()?))?;
            container.singleton::<dyn Dispatcher, _>(|container| {
                Ok(container.make::<ChannelManager>()?)
            })?;
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let container = app.container_handle();
            container
                .make::<EventDispatcher>()?
                .register_broadcast::<BroadcastNotificationCreated>();
            container.make::<QueueManager>()?.register(
                SendQueuedNotifications::NAME,
                Arc::new(SendQueuedNotifications),
            )?;
            #[cfg(feature = "sms")]
            container.make::<QueueManager>()?.register(
                super::sms::NativeSmsDelivery::NAME,
                Arc::new(super::sms::NativeSmsDelivery),
            )?;
            self.publishes(
                app,
                &[(
                    "resources/views/vendor/notifications/email.blade.html",
                    super::messages::EMAIL_VIEW.as_bytes(),
                )],
                "notification-views",
            )
        })
    }
}
