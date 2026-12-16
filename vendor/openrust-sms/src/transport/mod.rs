//! SMS messages, named provider drivers, and submission results.
//!
//! Direct sends and the notification channel share the same application-scoped manager.

mod facade;
mod failure;
mod native_queue;
pub(super) mod providers;
mod sms_manager;
mod sms_sender;

pub use super::sms_delivery::QueuedSmsStatus;
pub use facade::Sms;
pub use failure::{SmsFailure, SmsFailureKind};
pub(super) use native_queue::NativeSmsDelivery;
pub(crate) use native_queue::queue_native;
pub(crate) use openrust::notifications::sms::international_number;
pub use openrust::notifications::sms::{SmsDeliveryStatus, SmsSubmission, SmsSubmissionStatus};
pub use openrust::notifications::sms::{SmsMessage, SmsTemplate, SmsTemplateParameters};
pub use sms_manager::SmsManager;
pub use sms_sender::SmsSender;

use serde_json::Value;

use super::{NotificationFuture, NotificationResult, delivery};

/// Submits a message and returns the provider's response.
pub trait SmsDriver: Send + Sync {
    fn send(&self, message: SmsMessage) -> NotificationFuture<'_, NotificationResult<Value>>;
}
