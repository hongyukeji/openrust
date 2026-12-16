//! Notification delivery channels.

mod broadcast_channel;
mod database_channel;
mod mail_channel;
mod slack_channel;

use super::{Notifiable, Notification, NotificationFuture, NotificationResult};

pub use broadcast_channel::{BroadcastChannel, BroadcastNotificationCreated};
pub use database_channel::DatabaseChannel;
pub use mail_channel::MailChannel;
pub use slack_channel::SlackChannel;

/// The result of a channel delivery, available to notification events.
pub enum ChannelResponse {
    Mail(crate::mail::DeliveredMessage),
    Database(super::DatabaseNotification),
    Custom(serde_json::Value),
    Sms(super::sms::SmsSubmission),
}

/// Delivers a notification through one channel.
pub trait Channel: Send + Sync {
    fn send<'a>(
        &'a self,
        recipient: &'a dyn Notifiable,
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<ChannelResponse>>>;

    /// 限定已入队载荷的解码格式，防止同名渠道切换后接管不兼容的任务。
    fn queue_format(&self) -> Option<&'static str> {
        None
    }

    /// 在入队前为渠道携带额外的投递状态，普通渠道直接保留载荷。
    fn prepare_queued_payload(
        &self,
        payload: serde_json::Value,
    ) -> NotificationFuture<'_, NotificationResult<serde_json::Value>> {
        Box::pin(async move { Ok(payload) })
    }

    /// 带 Worker 上下文执行投递。渠道可在调用供应商前检查重放条件。
    fn deliver_queued<'a>(
        &'a self,
        _context: &'a mut crate::queue::JobContext<'_>,
        delivery: &'a super::QueuedNotification,
        payload: serde_json::Value,
    ) -> NotificationFuture<'a, NotificationResult<()>> {
        Box::pin(async move { delivery.send(self.send_queued(payload)).await })
    }

    fn queue_payload<'a>(
        &'a self,
        _recipient: &'a dyn Notifiable,
        _notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<serde_json::Value>>> {
        Box::pin(async {
            Err(super::delivery(
                "This channel does not support queue delivery.",
            ))
        })
    }

    fn send_queued(
        &self,
        _payload: serde_json::Value,
    ) -> NotificationFuture<'_, NotificationResult<Option<ChannelResponse>>> {
        Box::pin(async {
            Err(super::delivery(
                "This channel does not support queue delivery.",
            ))
        })
    }
}

pub fn secure_endpoint(endpoint: &str) -> Result<bool, url::ParseError> {
    let url = url::Url::parse(endpoint)?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(name)) => name == "localhost",
        None => false,
    };
    Ok(
        (url.scheme() == "https" || (url.scheme() == "http" && loopback))
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
    )
}
