use serde::{Deserialize, Serialize};
use serde_json::Value;

use openrust::support::facades::Facade;

use openrust::notifications::channels::{Channel, ChannelResponse};
use openrust::notifications::{
    Notifiable, Notification, NotificationFuture, NotificationResult, NotificationRoute,
};

use crate::{
    Sms, SmsMessage, delivery,
    sms_delivery::{SmsTicket, Status},
};

/// Sends notifications through configured SMS profiles.
#[derive(Default)]
pub struct SmsChannel {
    profile: Option<String>,
}

impl SmsChannel {
    /// Pins this channel to a named profile instead of using the application default.
    pub fn using(profile: impl Into<String>) -> Self {
        Self {
            profile: Some(profile.into()),
        }
    }

    fn prepare(
        &self,
        recipient: &dyn Notifiable,
        notification: &dyn Notification,
    ) -> NotificationResult<Option<PreparedSms>> {
        let Some(NotificationRoute::Sms(to)) =
            recipient.route_notification_for("sms", notification)?
        else {
            return Ok(None);
        };
        let Some(message) = notification.to_sms(recipient, to)? else {
            return Ok(None);
        };
        let profile = Sms::get_facade_root()
            .map_err(delivery)?
            .select_profile(self.profile.as_deref())?;
        Ok(Some(PreparedSms { profile, message }))
    }
}

#[derive(Deserialize, Serialize)]
struct PreparedSms {
    profile: String,
    message: SmsMessage,
}

impl PreparedSms {
    async fn send(self) -> NotificationResult<Option<ChannelResponse>> {
        self.message.validate()?;
        let response = Sms::driver(&self.profile)?.submit(self.message).await?;
        Ok(Some(ChannelResponse::Sms(response)))
    }
}

impl Channel for SmsChannel {
    fn queue_format(&self) -> Option<&'static str> {
        Some("sms.v1")
    }

    fn prepare_queued_payload(
        &self,
        payload: Value,
    ) -> NotificationFuture<'_, NotificationResult<Value>> {
        Box::pin(async move {
            Ok(serde_json::json!({"ticket": SmsTicket::admit().await?, "message": payload}))
        })
    }

    fn deliver_queued<'a>(
        &'a self,
        context: &'a mut openrust::queue::JobContext<'_>,
        delivery: &'a openrust::notifications::QueuedNotification,
        mut payload: Value,
    ) -> NotificationFuture<'a, NotificationResult<()>> {
        Box::pin(async move {
            let ticket = serde_json::from_value::<SmsTicket>(payload["ticket"].take()).map_err(
                |source| {
                    context.fail_without_retry();
                    crate::delivery(source)
                },
            )?;
            send_durable_sms(context, &ticket, delivery, self, payload["message"].take()).await
        })
    }

    fn send<'a>(
        &'a self,
        recipient: &'a dyn Notifiable,
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<ChannelResponse>>> {
        Box::pin(async move {
            match self.prepare(recipient, notification)? {
                Some(message) => message.send().await,
                None => Ok(None),
            }
        })
    }

    fn queue_payload<'a>(
        &'a self,
        recipient: &'a dyn Notifiable,
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<Value>>> {
        Box::pin(async move {
            self.prepare(recipient, notification)?
                .map(|mut message| {
                    message.message.ensure_id();
                    serde_json::to_value(message)
                })
                .transpose()
                .map_err(delivery)
        })
    }

    fn send_queued(
        &self,
        payload: Value,
    ) -> NotificationFuture<'_, NotificationResult<Option<ChannelResponse>>> {
        Box::pin(async move {
            let message: PreparedSms = serde_json::from_value(payload)
                .map_err(|_| delivery("The queued SMS is invalid."))?;
            message.send().await
        })
    }
}

use openrust::queue::JobContext;

async fn send_durable_sms(
    context: &mut JobContext<'_>,
    ticket: &SmsTicket,
    delivery: &openrust::notifications::QueuedNotification,
    channel: &dyn Channel,
    payload: Value,
) -> NotificationResult<()> {
    let ledger = ticket
        .ledger()
        .inspect_err(|_| context.fail_without_retry())?;
    let status = ledger
        .status()
        .await
        .inspect_err(|_| context.fail_without_retry())?;
    let previous = match status {
        Some(Status::Accepted) => return Ok(()),
        Some(previous @ (Status::Ready | Status::Retryable)) => previous,
        _ => return stop_sms(context, ledger.id(), status),
    };
    if !delivery.can_send().await? {
        return delivery.skipped().await;
    }
    let owner = crate::new_id()?;
    if !ledger
        .claim(previous, &owner)
        .await
        .inspect_err(|_| context.fail_without_retry())?
    {
        let status = ledger
            .status()
            .await
            .inspect_err(|_| context.fail_without_retry())?;
        return stop_sms(context, ledger.id(), status);
    }
    let result = channel.send_queued(payload).await;
    match ledger.finish(&owner, &result).await {
        Ok(Status::Accepted | Status::Retryable) => {}
        Ok(Status::Unknown) => {
            let _ = delivery.complete(result).await;
            return stop_sms(context, ledger.id(), Some(Status::Unknown));
        }
        Ok(_) => context.fail_without_retry(),
        Err(error) => {
            context.fail_without_retry();
            let _ = delivery.complete(result).await;
            return Err(error);
        }
    }
    delivery.complete(result).await
}

pub(crate) fn stop_sms(
    context: &mut JobContext<'_>,
    id: uuid::Uuid,
    status: Option<Status>,
) -> NotificationResult<()> {
    if status == Some(Status::Accepted) {
        return Ok(());
    }
    context.fail_without_retry();
    let message = if status == Some(Status::Rejected) {
        format!("短信投递 {id} 已被供应商拒绝。")
    } else {
        format!("无法确认短信投递 {id} 的受理结果，请核对供应商记录。")
    };
    Err(crate::delivery(message))
}
