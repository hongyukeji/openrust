//! Mail transport contracts and adapters.

mod api_transport;
mod composite_transport;
mod log_transport;
mod sendmail_transport;
#[cfg(any(feature = "ses", feature = "sesv2"))]
mod ses_transport;
mod smtp_transport;

use super::{Email, MailFuture, MailResult, SentMessage};

pub(super) use api_transport::{ApiTransport, Provider as ApiProvider};
pub(super) use composite_transport::CompositeTransport;
pub use log_transport::LogTransport;
pub(super) use sendmail_transport::SendmailTransport;
#[cfg(any(feature = "ses", feature = "sesv2"))]
pub(super) use ses_transport::SesTransport;
pub use smtp_transport::SmtpTransport;

/// Submits a composed message to its destination.
pub trait Transport: Send + Sync {
    fn send<'a>(&'a self, message: &'a Email) -> MailFuture<'a, MailResult<SentMessage>>;
}

/// Captures sent mail in memory for the current mailer.
#[derive(Default)]
pub struct ArrayTransport(std::sync::Mutex<Vec<super::DeliveredMessage>>);

impl ArrayTransport {
    pub fn messages(&self) -> Vec<super::DeliveredMessage> {
        self.0
            .lock()
            .expect("array mail transport lock poisoned")
            .clone()
    }
}

impl Transport for ArrayTransport {
    fn send<'a>(&'a self, message: &'a Email) -> MailFuture<'a, MailResult<SentMessage>> {
        Box::pin(async move {
            let sent = super::DeliveredMessage::new(message.clone(), SentMessage::default());
            self.0
                .lock()
                .expect("array mail transport lock poisoned")
                .push(sent);
            Ok(SentMessage::default())
        })
    }
}
