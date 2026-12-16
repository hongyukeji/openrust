//! 短信通知的消息和回执数据类型。
mod message;
mod submission;
use super::{NotificationResult, delivery};
pub use message::{SmsMessage, SmsTemplate, SmsTemplateParameters, international_number};
pub use submission::{SmsDeliveryStatus, SmsSubmission, SmsSubmissionStatus};
