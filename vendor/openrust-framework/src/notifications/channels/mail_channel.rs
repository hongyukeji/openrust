use serde_json::Value;

use crate::{
    mail::{DeliveryRecipients as Recipients, Mail, PreparedMail},
    notifications::{
        Notifiable, Notification, NotificationError, NotificationFuture, NotificationResult,
        NotificationRoute, delivery, messages::MailDelivery,
    },
    support::Str,
};

use super::{Channel, ChannelResponse};

/// Delivers notifications using the current application's mail manager.
pub struct MailChannel;

impl MailChannel {
    async fn prepare(
        recipient: &dyn Notifiable,
        notification: &dyn Notification,
    ) -> NotificationResult<Option<PreparedMail>> {
        let Some(message) = notification.to_mail(recipient)? else {
            return Ok(None);
        };
        let (mailable, recipients): (Box<dyn crate::mail::Mailable>, _) = match message {
            MailDelivery::Message(mut message) => {
                let Some(NotificationRoute::Mail(addresses)) =
                    recipient.route_notification_for("mail", notification)?
                else {
                    return Ok(None);
                };
                if addresses.is_empty() {
                    return Ok(None);
                }
                if matches!(message.envelope.subject.as_str(), "" | "0") {
                    let kind = notification.kind();
                    let base = kind.split_once('<').map_or(kind, |(base, _)| base);
                    let name = base.rsplit("::").next().unwrap_or(base);
                    message.envelope.subject = Str::title(&Str::snake(name, " "));
                }
                (message, Recipients::to(addresses))
            }
            MailDelivery::Mailable(mailable) => (mailable, Recipients::default()),
        };
        let mailer = Mail::mailer(mailable.mailer()).map_err(NotificationError::Mail)?;
        PreparedMail::prepare(&mailer, mailable.as_ref(), recipients)
            .map(|message| Some(message.with_kind(notification.kind())))
            .map_err(NotificationError::Mail)
    }
}

impl Channel for MailChannel {
    fn send<'a>(
        &'a self,
        recipient: &'a dyn Notifiable,
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<ChannelResponse>>> {
        Box::pin(async move {
            let Some(message) = Self::prepare(recipient, notification).await? else {
                return Ok(None);
            };
            let sent = message.send(false).await.map_err(NotificationError::Mail)?;
            Ok(sent.map(ChannelResponse::Mail))
        })
    }

    fn queue_payload<'a>(
        &'a self,
        recipient: &'a dyn Notifiable,
        notification: &'a dyn Notification,
    ) -> NotificationFuture<'a, NotificationResult<Option<Value>>> {
        Box::pin(async move {
            Self::prepare(recipient, notification)
                .await?
                .map(|message| message.encrypt().map(Value::String))
                .transpose()
                .map_err(NotificationError::Mail)
        })
    }

    fn send_queued(
        &self,
        payload: Value,
    ) -> NotificationFuture<'_, NotificationResult<Option<ChannelResponse>>> {
        Box::pin(async move {
            let ciphertext = payload
                .as_str()
                .ok_or_else(|| delivery("邮件通知任务格式无效"))?;
            let message = PreparedMail::decrypt(ciphertext).map_err(NotificationError::Mail)?;
            let sent = message.send(true).await.map_err(NotificationError::Mail)?;
            Ok(sent.map(ChannelResponse::Mail))
        })
    }
}
