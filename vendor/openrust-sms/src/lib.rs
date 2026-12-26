//! 短信服务、供应商配置和独立队列投递。
mod channel;
pub mod configuration;
pub mod sms;
mod sms_delivery;
mod transport;

use std::sync::Arc;

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{Application, StartupError},
    http::HttpFuture,
    notifications::{ChannelManager, NotificationError, NotificationFuture, NotificationResult},
    queue::QueueManager,
    support::{ProviderResult, ServiceProvider},
};

use ::openrust;
pub use channel::SmsChannel;
use openrust::{Result, fail};
pub use transport::{
    QueuedSmsStatus, Sms, SmsDeliveryStatus, SmsDriver, SmsFailure, SmsFailureKind, SmsManager,
    SmsMessage, SmsSender, SmsSubmission, SmsSubmissionStatus, SmsTemplate, SmsTemplateParameters,
};

fn delivery(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> NotificationError {
    NotificationError::Delivery {
        source: source.into(),
    }
}

fn new_id() -> NotificationResult<String> {
    Ok(openrust::str::uuid7().to_string())
}

pub fn package_providers() -> Vec<Box<dyn ServiceProvider>> {
    vec![Box::new(SmsServiceProvider)]
}

pub struct SmsServiceProvider;

impl ServiceProvider for SmsServiceProvider {
    fn config(
        &self,
        config: &dyn openrust::contracts::config::Repository,
        env: &openrust::config::Environment,
    ) -> ProviderResult {
        self.merge_startup_config(config, configuration::load(env)?, "sms")?;
        Ok(())
    }
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            app.container().singleton::<SmsManager, _>(|container| {
                Ok(Arc::new(SmsManager::new(
                    container.get::<dyn openrust::contracts::config::Repository>("config")?,
                )))
            })?;
            app.make::<ChannelManager>()
                .await?
                .extend("sms", Arc::new(SmsChannel::default()));
            Ok(())
        })
    }

    fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            let queue = app.make::<QueueManager>().await?;
            app.make::<SmsManager>()
                .await?
                .validate(&queue)
                .map_err(StartupError::Sms)?;
            queue.register(
                transport::NativeSmsDelivery::NAME,
                Arc::new(transport::NativeSmsDelivery),
            )?;
            Ok(())
        })
    }
}

/// 将类型化通知交给短信服务的投递路径。
#[derive(Clone, Copy, Debug)]
pub struct SmsNotification;

impl openrust::notification::Channel for SmsNotification {
    const NAME: &'static str = "sms";
    type Route = sms::PhoneNumber;
    type Message = sms::Message;

    async fn send(route: Self::Route, message: Self::Message) -> Result<()> {
        sms::to(route).prepare(message)?.send().await.map(drop)
    }

    async fn queue(
        route: Self::Route,
        message: Self::Message,
        options: openrust::queue::DispatchOptions,
        subject: &'static str,
    ) -> Result<()> {
        sms::to(route)
            .prepare(message)?
            .queue(options, Some(subject))
            .await
    }
}
