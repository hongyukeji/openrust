//! SMS messages, named provider drivers, and submission results.
//!
//! Direct sends and the notification channel share the same application-scoped manager.

#[cfg(feature = "sms")]
mod facade;
#[cfg(feature = "sms")]
mod failure;
mod message;
#[cfg(feature = "sms")]
mod native_queue;
#[cfg(feature = "sms")]
pub(super) mod providers;
#[cfg(feature = "sms")]
mod sms_manager;
#[cfg(feature = "sms")]
mod sms_sender;
mod submission;

#[cfg(feature = "sms")]
pub use super::sms_delivery::QueuedSmsStatus;
#[cfg(feature = "sms")]
pub use facade::Sms;
#[cfg(feature = "sms")]
pub use failure::{SmsFailure, SmsFailureKind};
#[cfg(feature = "sms")]
pub(super) use message::international_number;
pub use message::{SmsMessage, SmsTemplate, SmsTemplateParameters};
#[cfg(feature = "sms")]
pub(super) use native_queue::NativeSmsDelivery;
#[cfg(feature = "sms")]
pub(crate) use native_queue::queue_native;
#[cfg(feature = "sms")]
pub use sms_manager::SmsManager;
#[cfg(feature = "sms")]
pub use sms_sender::SmsSender;
pub use submission::{SmsDeliveryStatus, SmsSubmission, SmsSubmissionStatus};

use serde_json::Value;

use super::{NotificationFuture, NotificationResult, delivery};

/// Submits a message and returns the provider's response.
pub trait SmsDriver: Send + Sync {
    fn send(&self, message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>>;
}
